//! Resolve, fetch and prepare dependencies.
//!
//! Each dependency is one of:
//! - a cxpm package (has `cxpm.toml`): its library targets are compiled inside
//!   the project's own ninja build, with the project's flags;
//! - a CMake package (has `CMakeLists.txt`): built once per configuration
//!   into the shared store, then linked as static libraries;
//! - header-only (neither): its `include/` dir (or root) is added to the include path.

use crate::project::{Project, write_if_changed};
use anyhow::{Context, Result, anyhow, bail};
use cxpm_build::{Prebuilt, TargetKind, TargetSpec, cmake};
use cxpm_fetch::{GitRef, Source, Store};
use cxpm_manifest::{DependencySource, Manifest};
use cxpm_resolve::{LOCK_FILE_NAME, Loaded, Lockfile, Request};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// What the resolver carries for each request.
#[derive(Clone)]
struct DepRequest {
    source: Source,
    cmake_args: Vec<String>,
}

#[derive(Default)]
pub struct Deps {
    /// Library targets from cxpm dependencies, dependents first.
    pub native: Vec<TargetSpec>,
    /// CMake and header-only dependencies, libs in link order.
    pub prebuilt: Prebuilt,
    /// Install prefixes of CMake dependencies (for `find_package`).
    pub cmake_prefixes: Vec<PathBuf>,
    /// Dependencies that are not CMake packages.
    pub non_cmake: Vec<String>,
}

pub fn install(project: &Project, update: bool) -> Result<Deps> {
    let lock_path = project.root.join(LOCK_FILE_NAME);
    let lock_exists = lock_path.exists();
    if project.manifest.dependencies.is_empty() && !lock_exists {
        return Ok(Deps::default());
    }
    let previous: Option<Lockfile> = match (update, lock_exists) {
        (false, true) => Some(fs::read_to_string(&lock_path)?.parse()?),
        _ => None,
    };

    let store = Store::new(Store::default_root()?);
    let root_requests = requests(&project.manifest, &project.root, Path::new(""))?;
    let mut dirs: HashMap<String, PathBuf> = HashMap::new();
    let mut cmake_args: HashMap<String, Vec<String>> = HashMap::new();

    let resolution = cxpm_resolve::resolve(root_requests, previous.as_ref(), |req, pin| {
        let fetched = store
            .fetch(&req.name, &req.source.source, pin)
            .map_err(|e| e.to_string())?;
        if fetched.downloaded {
            let short = fetched
                .pin
                .as_deref()
                .map(|p| &p[..p.len().min(12)])
                .unwrap_or("");
            eprintln!("  Downloaded {} {short}", req.name);
        }
        let deps = match read_manifest(&fetched.dir).map_err(|e| e.to_string())? {
            None => vec![],
            Some(m) => {
                // Path dependencies only make sense next to other local code.
                let local_base = req.spec.strip_prefix("path+").map(Path::new);
                match local_base {
                    Some(base) => requests(&m, &fetched.dir, base),
                    None => requests_no_paths(&m, &fetched.dir),
                }
                .map_err(|e| e.to_string())?
            }
        };
        dirs.insert(req.name.clone(), fetched.dir);
        cmake_args.insert(req.name.clone(), req.source.cmake_args.clone());
        Ok(Loaded {
            pin: fetched.pin,
            deps,
        })
    })?;
    write_if_changed(&lock_path, &resolution.lock.to_toml())?;

    // Prepare dependencies before their dependents, so CMake packages can
    // find the packages they depend on.
    let mut deps = Deps::default();
    let mut native = Vec::new();
    let mut prebuilt_libs: Vec<Vec<PathBuf>> = Vec::new();
    let mut compiler_version = None;
    for name in resolution.order.iter().rev() {
        let dir = &dirs[name];
        let pin = resolution.lock.find(name).and_then(|p| p.pin.clone());
        if let Some(m) = read_manifest(dir)? {
            let specs = lib_targets(name, dir, &m)?;
            native.push(specs);
            deps.non_cmake.push(name.clone());
        } else if dir.join("CMakeLists.txt").is_file() {
            let version = compiler_version.get_or_insert_with(|| compiler_id(&project.cxx));
            let dep = CmakeDep {
                name,
                src: dir,
                pin: pin.as_deref(),
                extra_args: &cmake_args[name],
            };
            let prefix = build_cmake_dep(project, &store, &dep, version, &deps.cmake_prefixes)?;
            let installed = cmake::installed(&prefix);
            deps.prebuilt.includes.extend(installed.includes);
            prebuilt_libs.push(installed.libs);
            deps.cmake_prefixes.push(prefix);
        } else {
            let include = dir.join("include");
            deps.prebuilt.includes.push(if include.is_dir() {
                include
            } else {
                dir.clone()
            });
            deps.non_cmake.push(name.clone());
        }
    }
    // Link order: dependents first.
    deps.native = native.into_iter().rev().flatten().collect();
    deps.prebuilt.libs = prebuilt_libs.into_iter().rev().flatten().collect();
    Ok(deps)
}

fn read_manifest(dir: &Path) -> Result<Option<Manifest>> {
    let path = dir.join(cxpm_manifest::FILE_NAME);
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let m = text
        .parse()
        .with_context(|| format!("in {}", path.display()))?;
    Ok(Some(m))
}

/// Dependency requests from a manifest. Path dependencies are resolved
/// against `dir`, and recorded in the lockfile relative to the project
/// (`rel_base` is `dir` relative to the project root).
fn requests(m: &Manifest, dir: &Path, rel_base: &Path) -> Result<Vec<Request<DepRequest>>> {
    m.dependencies
        .iter()
        .map(|(name, dep)| {
            let (spec, source) = match &dep.source {
                DependencySource::Path { path } => {
                    let abs = dir.join(path);
                    let abs = abs.canonicalize().with_context(|| {
                        format!("path dependency `{name}`: {} not found", abs.display())
                    })?;
                    let rel = normalize(&rel_base.join(path));
                    (format!("path+{}", rel.display()), Source::Path(abs))
                }
                other => {
                    let source = remote_source(other);
                    (source.spec(), source)
                }
            };
            Ok(Request {
                name: name.clone(),
                spec,
                source: DepRequest {
                    source,
                    cmake_args: dep.cmake_args.clone(),
                },
            })
        })
        .collect()
}

fn requests_no_paths(m: &Manifest, dir: &Path) -> Result<Vec<Request<DepRequest>>> {
    if let Some((name, _)) = m
        .dependencies
        .iter()
        .find(|(_, d)| matches!(d.source, DependencySource::Path { .. }))
    {
        bail!(
            "{} has a path dependency `{name}`; path dependencies are only allowed in local packages",
            dir.display()
        );
    }
    requests(m, dir, Path::new(""))
}

fn remote_source(dep: &DependencySource) -> Source {
    match dep.clone() {
        DependencySource::Git { git, reference } => Source::Git {
            url: git,
            reference: match reference {
                cxpm_manifest::GitRef::DefaultBranch => GitRef::DefaultBranch,
                cxpm_manifest::GitRef::Tag(t) => GitRef::Tag(t),
                cxpm_manifest::GitRef::Branch(b) => GitRef::Branch(b),
                cxpm_manifest::GitRef::Rev(r) => GitRef::Rev(r),
            },
        },
        DependencySource::Url { url, sha256 } => Source::Url { url, sha256 },
        DependencySource::Path { .. } => unreachable!("handled by the caller"),
    }
}

/// Remove `.` and `a/..` without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn lib_targets(name: &str, dir: &Path, m: &Manifest) -> Result<Vec<TargetSpec>> {
    let specs: Vec<TargetSpec> = m
        .effective_targets()
        .into_iter()
        .filter(|(_, t)| t.kind == cxpm_manifest::TargetKind::Lib)
        .map(|(target, t)| TargetSpec {
            name: target,
            kind: TargetKind::Lib,
            root: dir.to_path_buf(),
            package: Some(name.to_string()),
            sources: t.sources,
            include: t.include,
        })
        .collect();
    if specs.is_empty() {
        bail!("dependency `{name}` has no library targets to link");
    }
    Ok(specs)
}

/// Build a CMake dependency and return its install prefix. Pinned sources are
/// built once per configuration into the shared store; path sources are
/// rebuilt incrementally inside the project.
struct CmakeDep<'a> {
    name: &'a str,
    src: &'a Path,
    pin: Option<&'a str>,
    extra_args: &'a [String],
}

fn build_cmake_dep(
    project: &Project,
    store: &Store,
    dep: &CmakeDep,
    compiler: &str,
    dep_prefixes: &[PathBuf],
) -> Result<PathBuf> {
    let CmakeDep {
        name,
        src,
        pin,
        extra_args,
    } = *dep;
    let base = match pin {
        Some(pin) => {
            let prefixes: Vec<String> = dep_prefixes
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            let key = cmake::build_key(&[
                "cmake-v1",
                name,
                pin,
                project.cfg.profile.dir_name(),
                if project.cfg.lto { "lto" } else { "" },
                &project.cfg.std,
                &project.cxx,
                compiler,
                &prefixes.join(";"),
                &extra_args.join("\n"),
            ]);
            store.root().join("build").join(format!("{name}-{key}"))
        }
        None => project.build_dir().join("cmake-deps").join(name),
    };
    let prefix = base.join("prefix");
    let done = prefix.join(".cxpm-complete");
    if pin.is_some() && done.exists() {
        return Ok(prefix);
    }
    eprintln!("  Building {name} (cmake)");
    let mut args = cmake::configure_args(
        &project.cfg,
        cmake::Role::Dependency,
        dep_prefixes,
        Some(&prefix),
    );
    args.extend(extra_args.iter().cloned());
    cmake::build(src, &base.join("build"), &args, true).map_err(|e| {
        anyhow!(
            "dependency `{name}`: {e}\n  \
             If it tries to build tests or examples it doesn't ship, turn them off in \
             cxpm.toml, e.g. cmake-args = [\"-D<OPTION>=OFF\"]"
        )
    })?;
    fs::write(&done, "")?;
    Ok(prefix)
}

/// First line of `<cxx> --version`, so a compiler upgrade rebuilds dependencies.
fn compiler_id(cxx: &str) -> String {
    Command::new(cxx)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().next().map(str::to_string))
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::normalize;
    use std::path::{Path, PathBuf};

    #[test]
    fn normalize_is_lexical() {
        assert_eq!(normalize(Path::new("a/./b/../c")), PathBuf::from("a/c"));
        assert_eq!(normalize(Path::new("../x")), PathBuf::from("../x"));
        assert_eq!(normalize(Path::new("libs/a/../../b")), PathBuf::from("b"));
        assert_eq!(
            normalize(Path::new("../a/../../b")),
            PathBuf::from("../../b")
        );
    }
}
