//! Resolve, fetch and prepare dependencies.
//!
//! Registry requirements (`fmt = "11"`) are solved to exact versions first;
//! then the whole graph is walked with every package as a concrete source
//! (tarball, git commit or path). If git/path packages reveal more registry
//! requirements, they are added and the solve repeats.
//!
//! Each dependency is then one of:
//! - a cxpm package (has `cxpm.toml`): its library targets are compiled inside
//!   the project's own ninja build, with the project's flags;
//! - a CMake package (has `CMakeLists.txt`): built once per configuration
//!   into the shared store; usage requirements come from its pkg-config
//!   files when it has them, otherwise from its static libraries;
//! - header-only (neither): its `include/` dir (or root) is added to the include path.

pub use crate::index::Refresh;
use crate::project::{Project, write_if_changed};
use anyhow::{Context, Result, anyhow, bail};
use cxpm_build::{Prebuilt, TargetKind, TargetSpec, cmake};
use cxpm_fetch::{GitRef, Source, Store};
use cxpm_manifest::{Dependency, DependencySource, Manifest};
use cxpm_registry::Registry;
use cxpm_resolve::registry::{Candidate, Requirement, Version, VersionReq};
use cxpm_resolve::{Loaded, Lockfile, Request, Resolution};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, TryLockError};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// What the resolver carries for each request.
#[derive(Clone)]
struct DepRequest {
    source: Source,
    cmake_args: Vec<String>,
    /// Set for registry packages: their dependencies come from the index.
    registry: Option<Version>,
}

#[derive(Default)]
pub struct Deps {
    /// Library targets from cxpm dependencies, dependents first.
    pub native: Vec<TargetSpec>,
    /// CMake and header-only dependencies, libs in link order.
    pub prebuilt: Prebuilt,
    /// Install prefixes of CMake dependencies (for `find_package`).
    pub cmake_prefixes: Vec<PathBuf>,
    /// The CMake packages from the registry: name and install prefix, each
    /// after the ones it needs.
    pub cmake_packages: Vec<(String, PathBuf)>,
    /// Header-only dependencies (neither cxpm nor CMake): name and include dir.
    pub header_only: Vec<(String, PathBuf)>,
    /// CMake targets each registry CMake package was linked through (the
    /// recipe's `cmake-targets`, or the ones the probe found).
    pub cmake_targets: HashMap<String, Vec<String>>,
    /// System libraries a recipe says to link, per package (`ws2_32`).
    pub system_links: HashMap<String, Vec<String>>,
}

/// `$CXPM_REGISTRY` (a directory of package files), or the package list
/// (downloaded, merged with the built-in copy; see `index`).
pub fn registry(refresh: Refresh) -> Result<Registry> {
    match std::env::var_os("CXPM_REGISTRY") {
        Some(dir) => Ok(Registry::from_dir(Path::new(&dir))?),
        None => Ok(crate::index::load(&Store::default_root()?, refresh)),
    }
}

/// The registry, as the solver sees it.
struct Index<'a>(&'a Registry);

impl cxpm_resolve::registry::Index for Index<'_> {
    fn versions(&self, name: &str) -> Option<Vec<Candidate>> {
        self.0.get(name).map(|p| {
            p.versions
                .iter()
                .map(|r| Candidate {
                    version: r.semver(),
                    deps: r.dependency_reqs(),
                })
                .collect()
        })
    }
}

/// State shared while turning manifests into requests.
struct Ctx<'a> {
    registry: &'a Registry,
    versions: &'a BTreeMap<String, Version>,
    /// Registry requirements the current solution doesn't cover yet.
    discovered: Mutex<Vec<Requirement>>,
    /// Which recipe settings apply (`Project::platforms`).
    platforms: Vec<&'static str>,
}

const ROOT: &str = "your project";

/// Install the dependencies. `update` re-resolves (and downloads the package
/// list first). If installing fails and a fresh package list differs (a
/// lockfile from a newer list, a fixed recipe), it tries once more.
pub fn install(project: &Project, update: bool) -> Result<Deps> {
    let refresh = if update { Refresh::Now } else { Refresh::Never };
    match install_with(project, update, refresh) {
        Err(e)
            if !update
                && std::env::var_os("CXPM_REGISTRY").is_none()
                && crate::index::refresh(&Store::default_root()?).unwrap_or(false) =>
        {
            install_with(project, update, Refresh::Never).map_err(|again| {
                // Report the first failure if the fresh list didn't help.
                if again.to_string() == e.to_string() {
                    e
                } else {
                    again
                }
            })
        }
        result => result,
    }
}

fn install_with(project: &Project, update: bool, refresh: Refresh) -> Result<Deps> {
    let lock_path = project.lock.clone();
    let lock_exists = lock_path.exists();
    let root_deps = root_dependencies(&project.manifest);
    if root_deps.is_empty() && !lock_exists {
        return Ok(Deps::default());
    }
    let previous: Option<Lockfile> = match (update, lock_exists) {
        (false, true) => Some(fs::read_to_string(&lock_path)?.parse()?),
        _ => None,
    };
    let locked = locked_versions(previous.as_ref());
    let registry = registry(refresh)?;
    let store = Store::new(Store::default_root()?);

    let mut reqs: Vec<Requirement> = registry_reqs(&root_deps, ROOT)?;
    let mut round = 0;
    let (resolution, dirs, cmake_args) = loop {
        let versions = cxpm_resolve::registry::solve(&reqs, &Index(&registry), &locked)?;
        let ctx = Ctx {
            registry: &registry,
            versions: &versions,
            discovered: Mutex::new(Vec::new()),
            platforms: project.platforms(),
        };
        let walked = walk(project, &store, &ctx, previous.as_ref())?;
        let discovered = ctx.discovered.into_inner().unwrap();
        if discovered.is_empty() {
            break walked;
        }
        round += 1;
        if round > 10 {
            bail!("registry requirements did not settle after {round} rounds");
        }
        reqs.extend(discovered);
    };
    write_if_changed(&lock_path, &resolution.lock.to_toml())?;
    prepare(project, &store, &registry, &resolution, &dirs, &cmake_args)
}

type Walked = (
    Resolution,
    HashMap<String, PathBuf>,
    HashMap<String, Vec<String>>,
);

/// Fetch every package in the graph, given exact registry versions.
fn walk(
    project: &Project,
    store: &Store,
    ctx: &Ctx,
    previous: Option<&Lockfile>,
) -> Result<Walked> {
    let root_requests = requests(
        &root_dependencies(&project.manifest),
        &project.root,
        Some(Path::new("")),
        ROOT,
        ctx,
    )?;
    let dirs = Mutex::new(HashMap::new());
    let cmake_args = Mutex::new(HashMap::new());
    let resolution = cxpm_resolve::resolve(root_requests, previous, |req, pin| {
        let fetched = store
            .fetch(&req.name, &req.source.source, pin)
            .map_err(|e| e.to_string())?;
        if fetched.downloaded {
            let short = fetched
                .pin
                .as_deref()
                .map(|p| &p[..p.len().min(12)])
                .unwrap_or("");
            match &req.source.registry {
                Some(v) => eprintln!("  Downloaded {} {v}", req.name),
                None => eprintln!("  Downloaded {} {short}", req.name),
            }
        }
        let deps = match &req.source.registry {
            Some(version) => {
                let release = ctx.registry.get(&req.name).and_then(|p| p.release(version));
                let reqs = release.map(|r| r.dependency_reqs()).unwrap_or_default();
                reqs.iter()
                    .map(|(name, _)| registry_request(name, &ctx.versions[name], &[], ctx))
                    .collect::<Result<_>>()
            }
            None => match read_manifest(&fetched.dir) {
                Ok(None) => Ok(vec![]),
                // Path dependencies only make sense next to other local code.
                Ok(Some(m)) => {
                    let local_base = req.spec.strip_prefix("path+").map(Path::new);
                    requests(&m.dependencies, &fetched.dir, local_base, &req.name, ctx)
                }
                Err(e) => Err(e),
            },
        }
        .map_err(|e| format!("{e:#}"))?;
        // A recipe can point into the download (`subdir = "build/cmake"`).
        let subdir = req.source.registry.as_ref().and_then(|v| {
            let release = ctx.registry.get(&req.name)?.release(v)?;
            release.subdir.clone()
        });
        let dir = match subdir {
            Some(sub) => {
                let dir = sub.split('/').fold(fetched.dir, |d, part| d.join(part));
                if !dir.is_dir() {
                    return Err(format!("{}: {} is not in the download", req.name, sub));
                }
                dir
            }
            None => fetched.dir,
        };
        dirs.lock().unwrap().insert(req.name.clone(), dir);
        cmake_args
            .lock()
            .unwrap()
            .insert(req.name.clone(), req.source.cmake_args.clone());
        Ok(Loaded {
            pin: fetched.pin,
            deps,
        })
    })?;
    Ok((
        resolution,
        dirs.into_inner().unwrap(),
        cmake_args.into_inner().unwrap(),
    ))
}

/// Build CMake dependencies (dependencies before dependents, so they can
/// `find_package` each other) and collect what the project needs to use them.
fn prepare(
    project: &Project,
    store: &Store,
    registry: &Registry,
    resolution: &Resolution,
    dirs: &HashMap<String, PathBuf>,
    cmake_args: &HashMap<String, Vec<String>>,
) -> Result<Deps> {
    let mut deps = Deps::default();
    let mut native = Vec::new();
    let mut link: Vec<(Vec<PathBuf>, Vec<String>)> = Vec::new();
    let mut compiler_version = None;
    // Include folders of the packages cxpm compiles from a recipe's sources,
    // for CMake packages that depend on them (freeglut finds GLU's header).
    let mut source_includes: HashMap<&str, Vec<PathBuf>> = HashMap::new();
    // Dependencies no package needs on this OS (`without`), unless the
    // project asks for them itself.
    let roots = root_dependencies(&project.manifest);
    let platforms = project.platforms();
    let skip: Vec<&String> = resolution
        .order
        .iter()
        .filter_map(|name| {
            let p = resolution.lock.find(name)?;
            let (_, v) = p.source.strip_prefix("registry+")?.rsplit_once('@')?;
            registry.get(name)?.release(&v.parse().ok()?)
        })
        .flat_map(|r| r.without_for(&platforms))
        .filter(|name| !roots.contains_key(*name))
        .collect();
    let mut system_libs: Vec<String> = Vec::new();
    // Where each CMake package was installed, by name.
    let mut installed: BTreeMap<&str, PathBuf> = BTreeMap::new();
    for name in resolution.order.iter().rev() {
        if skip.contains(&name) {
            continue;
        }
        let recipe = resolution
            .lock
            .find(name)
            .and_then(|p| p.source.strip_prefix("registry+")?.rsplit_once('@'))
            .and_then(|(_, v)| registry.get(name)?.release(&v.parse().ok()?));
        // System libraries the recipe says to link (`ws2_32` for asio on MinGW).
        if let Some(libs) = recipe
            .map(|r| r.link_for(&platforms))
            .filter(|l| !l.is_empty())
        {
            for lib in &libs {
                if !system_libs.contains(lib) {
                    system_libs.push(lib.clone());
                }
            }
            deps.system_links.insert(name.clone(), libs);
        }
        // Definitions code using the package needs here (SDL2 on clang).
        for define in recipe
            .map(|r| r.defines_for(&platforms))
            .unwrap_or_default()
        {
            let flag = format!("-D{define}");
            if !deps.prebuilt.cflags.contains(&flag) {
                deps.prebuilt.cflags.push(flag);
            }
        }
        if let Some(why) = recipe.and_then(|r| r.unsupported_on(&platforms)) {
            let on = if project.cfg.mingw {
                "Windows with MinGW"
            } else if cfg!(windows) {
                "Windows with clang"
            } else {
                std::env::consts::OS
            };
            bail!("`{name}` doesn't build on {on} yet: {why}");
        }
        if cfg!(target_os = "linux")
            && let Some(libs) = registry.get(name).and_then(|p| p.system.linux.as_ref())
            && let Some(warning) = crate::system::check(name, libs)
        {
            eprintln!("{warning}");
        }
        let dir = &dirs[name];
        let pin = resolution.lock.find(name).and_then(|p| p.pin.clone());
        let release = resolution
            .lock
            .find(name)
            .and_then(|p| p.source.strip_prefix("registry+")?.rsplit_once('@'))
            .and_then(|(_, v)| registry.get(name)?.release(&v.parse().ok()?));
        if let Some(release) = release.filter(|r| !r.sources.is_empty()) {
            // The recipe says what to compile (no usable build system upstream).
            let include = if release.include.is_empty() {
                vec![".".into()]
            } else {
                release.include.clone()
            };
            source_includes.insert(name, include.iter().map(|i| dir.join(i)).collect());
            native.push(vec![TargetSpec {
                name: name.clone(),
                kind: TargetKind::Lib,
                root: dir.clone(),
                package: Some(name.clone()),
                sources: release.sources.clone(),
                include,
            }]);
        } else if let Some(m) = read_manifest(dir)? {
            native.push(lib_targets(name, dir, &m)?);
        } else if dir.join("CMakeLists.txt").is_file() {
            let version = compiler_version.get_or_insert_with(|| compiler_id(&project.cxx));
            let mut extra_args = cmake_args[name].clone();
            let headers: Vec<String> = release
                .into_iter()
                .flat_map(|r| r.dependencies.keys())
                .filter_map(|d| source_includes.get(d.as_str()))
                .flatten()
                .map(|p| p.display().to_string())
                .collect();
            if !headers.is_empty() {
                extra_args.push(format!("-DCMAKE_INCLUDE_PATH={}", headers.join(";")));
            }
            let dep = CmakeDep {
                name,
                src: dir,
                pin: pin.as_deref(),
                extra_args: &extra_args,
            };
            // A registry package sees only the packages it depends on, so it
            // builds the same (and once) whatever else a project uses. Others
            // don't list what they `find_package`: they see all built so far.
            let visible = if release.is_some() {
                let needs = dependencies_of(&resolution.lock, name);
                installed
                    .iter()
                    .filter(|(n, _)| needs.contains(**n))
                    .map(|(_, p)| p.clone())
                    .collect()
            } else {
                deps.cmake_prefixes.clone()
            };
            let prefix = build_cmake_dep(project, store, &dep, version, &visible)?;
            installed.insert(name, prefix.clone());
            deps.cmake_prefixes.push(prefix.clone());
            if release.is_some() {
                deps.cmake_packages.push((name.clone(), prefix.clone()));
            }
            let mut visible = visible;
            visible.push(prefix.clone());
            // Registry recipes name their CMake package: ask CMake how to use
            // it. Otherwise pkg-config files, or whatever was installed.
            let from_registry = resolution
                .lock
                .find(name)
                .is_some_and(|p| p.source.starts_with("registry+"));
            let package = registry
                .get(name)
                .filter(|_| from_registry)
                .and_then(|p| Some((p.cmake_find(release)?, p.cmake_targets.clone())));
            let probed = match package {
                Some((package, targets)) => {
                    match cmake_usage(project, &prefix, &visible, &package, &targets) {
                        Ok((usage, linked)) => {
                            deps.cmake_targets.insert(name.clone(), linked);
                            Some(usage)
                        }
                        Err(e) => {
                            eprintln!(
                                "  warning: could not ask CMake how to use `{name}` ({e}); \
                                 using its pkg-config files instead"
                            );
                            None
                        }
                    }
                }
                None => None,
            };
            let usage = match probed {
                Some(usage) => usage,
                None => match cmake::pkg_config(&prefix, &visible) {
                    Ok(Some(usage)) => usage,
                    Ok(None) => cmake::installed(&prefix),
                    Err(e) => {
                        eprintln!(
                            "  warning: could not read pkg-config files of `{name}` ({e}); \
                             its compile definitions and system libraries are missing"
                        );
                        cmake::installed(&prefix)
                    }
                },
            };
            for inc in usage.includes {
                if !deps.prebuilt.includes.contains(&inc) {
                    deps.prebuilt.includes.push(inc);
                }
            }
            for flag in usage.cflags {
                if !deps.prebuilt.cflags.contains(&flag) {
                    deps.prebuilt.cflags.push(flag);
                }
            }
            link.push((usage.libs, usage.link));
        } else {
            let include = dir.join("include");
            let include = if include.is_dir() {
                include
            } else {
                dir.clone()
            };
            deps.prebuilt.includes.push(include.clone());
            deps.header_only.push((name.clone(), include));
        }
    }
    // Link order: dependents first.
    deps.native = native.into_iter().rev().flatten().collect();
    for (libs, args) in link.into_iter().rev() {
        deps.prebuilt.libs.extend(libs);
        deps.prebuilt.link.extend(args);
    }
    // After every library that may need them.
    deps.prebuilt
        .link
        .extend(system_libs.iter().map(|l| format!("-l{l}")));
    // Some packages name other packages' libraries as plain `-lname` (curl:
    // `-lmbedtls`) without saying where they are: search every dependency's
    // lib folder. `-L` applies to every `-l`, wherever it stands.
    for prefix in &deps.cmake_prefixes {
        let lib = prefix.join("lib");
        if lib.is_dir() {
            deps.prebuilt
                .link
                .push(format!("-L{}", cxpm_build::path_text(&lib)));
        }
    }
    Ok(deps)
}

/// Every package `name` depends on, directly or not.
fn dependencies_of<'a>(lock: &'a Lockfile, name: &str) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    let mut todo: Vec<&str> = vec![name];
    while let Some(next) = todo.pop() {
        for dep in lock.find(next).into_iter().flat_map(|p| &p.dependencies) {
            if found.insert(dep.as_str()) {
                todo.push(dep);
            }
        }
    }
    found
}

/// Take the lock on a library's build folder, so two cxpm processes (an
/// editor and a terminal) don't build it at the same time. `waiting` is the
/// library to name if that takes a wait. Released when the file is dropped, or
/// when the process ends in any way. None where the file system has no locks:
/// then go on without, as before.
fn lock_build(base: &Path, waiting: Option<&str>) -> Result<Option<File>> {
    fs::create_dir_all(base).with_context(|| format!("creating {}", base.display()))?;
    let path = base.join(".cxpm-lock");
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => {
            if let Some(name) = waiting {
                eprintln!("  Waiting for another cxpm that is building {name}");
            }
            Ok(file.lock().is_ok().then_some(file))
        }
        Err(TryLockError::Error(_)) => Ok(None),
    }
}

/// Registry versions from the previous lockfile, preferred while they still fit.
fn locked_versions(lock: Option<&Lockfile>) -> BTreeMap<String, Version> {
    lock.into_iter()
        .flat_map(|l| &l.packages)
        .filter_map(|p| {
            let (name, version) = p.source.strip_prefix("registry+")?.split_once('@')?;
            Some((name.to_string(), Version::parse(version).ok()?))
        })
        .collect()
}

/// The project's own dependencies: normal plus dev. (A dependency's
/// dev-dependencies are never used.)
fn root_dependencies(m: &Manifest) -> BTreeMap<String, Dependency> {
    let mut all = m.dependencies.clone();
    all.extend(m.dev_dependencies.clone());
    all
}

fn registry_reqs(deps: &BTreeMap<String, Dependency>, by: &str) -> Result<Vec<Requirement>> {
    deps.iter()
        .filter_map(|(name, dep)| match &dep.source {
            DependencySource::Registry { version } => Some((name, version)),
            _ => None,
        })
        .map(|(name, version)| {
            Ok(Requirement {
                name: name.clone(),
                req: VersionReq::parse(version)?,
                by: by.to_string(),
            })
        })
        .collect()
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

/// Dependency requests from a manifest in `dir`, required by `by`.
///
/// `local_base` is `dir` relative to the project root when `dir` is local
/// code (the project or a path dependency); path dependencies are only
/// allowed there and are recorded in the lockfile relative to the project.
/// Registry dependencies the current solution doesn't cover are recorded in
/// `ctx.discovered` and skipped.
fn requests(
    deps: &BTreeMap<String, Dependency>,
    dir: &Path,
    local_base: Option<&Path>,
    by: &str,
    ctx: &Ctx,
) -> Result<Vec<Request<DepRequest>>> {
    let mut out = Vec::new();
    for (name, dep) in deps {
        let plain = |source: Source, spec: String| Request {
            name: name.clone(),
            spec,
            source: DepRequest {
                source,
                cmake_args: dep.cmake_args.clone(),
                registry: None,
            },
        };
        match &dep.source {
            DependencySource::Registry { version } => {
                let req = VersionReq::parse(version)?;
                match ctx.versions.get(name) {
                    Some(v) if req.matches(v) => {
                        out.push(registry_request(name, v, &dep.cmake_args, ctx)?)
                    }
                    _ => ctx.discovered.lock().unwrap().push(Requirement {
                        name: name.clone(),
                        req,
                        by: by.to_string(),
                    }),
                }
            }
            DependencySource::Path { path } => {
                let Some(base) = local_base else {
                    bail!(
                        "{} has a path dependency `{name}`; path dependencies are only allowed in local packages",
                        dir.display()
                    );
                };
                let abs = dir.join(path);
                if !abs.is_dir() {
                    bail!("path dependency `{name}`: {} not found", abs.display());
                }
                let abs = normalize(&std::path::absolute(&abs)?);
                // `/` in the lockfile, so it is the same on every OS.
                let rel = normalize(&base.join(path))
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(plain(Source::Path(abs), format!("path+{rel}")));
            }
            other => {
                let source = remote_source(other);
                let spec = source.spec();
                out.push(plain(source, spec));
            }
        }
    }
    Ok(out)
}

/// A request for an exact registry version.
fn registry_request(
    name: &str,
    version: &Version,
    extra_cmake_args: &[String],
    ctx: &Ctx,
) -> Result<Request<DepRequest>> {
    let release = ctx
        .registry
        .get(name)
        .and_then(|p| p.release(version))
        .ok_or_else(|| anyhow!("`{name}` {version} is not in the registry"))?;
    let checksum = release.sha256.as_ref().or(release.sha512.as_ref());
    let source = match (&release.url, checksum, &release.git, &release.rev) {
        (Some(url), Some(sha), _, _) => Source::Url {
            url: url.clone(),
            sha256: Some(sha.clone()),
            mirrors: release.mirrors.clone(),
        },
        (_, _, Some(git), Some(rev)) => Source::Git {
            url: git.clone(),
            reference: GitRef::Rev(rev.clone()),
        },
        _ => unreachable!("validated by the registry"),
    };
    let mut cmake_args = release.cmake_args_for(&ctx.platforms);
    cmake_args.extend(extra_cmake_args.iter().cloned());
    Ok(Request {
        name: name.to_string(),
        spec: format!("registry+{name}@{version}"),
        source: DepRequest {
            source,
            cmake_args,
            registry: Some(version.clone()),
        },
    })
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
        DependencySource::Url { url, sha256 } => Source::Url {
            url,
            sha256,
            mirrors: Vec::new(),
        },
        DependencySource::Registry { .. } | DependencySource::Path { .. } => {
            unreachable!("handled by the caller")
        }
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

/// How to use an installed CMake package, from CMake itself. Cached in the
/// prefix: a prefix's contents never change once built (its folder name is
/// the build key), and path dependencies don't come from the registry.
fn cmake_usage(
    project: &Project,
    prefix: &Path,
    prefixes: &[PathBuf],
    package: &str,
    targets: &[String],
) -> Result<(Prebuilt, Vec<String>)> {
    // The name changes whenever what the probe returns changes, so old
    // answers aren't reused (v2: link libraries taken whole; v3: targets).
    let cache = prefix.join(".cxpm-usage-v3");
    let cached = || fs::read_to_string(&cache).ok().and_then(|t| read_usage(&t));
    if let Some(usage) = cached() {
        return Ok(with_prefix_include(usage, prefix));
    }
    let base = prefix.parent().unwrap_or(prefix);
    let _lock = lock_build(base, None)?;
    if let Some(usage) = cached() {
        return Ok(with_prefix_include(usage, prefix));
    }
    let mut args = cmake::configure_args(
        &project.cfg,
        cmake::Role::Dependency,
        prefixes,
        None,
        cfg!(windows) && !project.cfg.mingw,
    );
    args.push(crate::ninja::cmake_arg()?);
    let dir = base.join("usage-probe");
    let usage = cmake::probe_usage(&dir, &args, package, targets).map_err(|e| anyhow!("{e}"))?;
    let _ = fs::remove_dir_all(&dir);
    // Renamed into place: others read it without the lock.
    let new = base.join(".cxpm-usage-new");
    fs::write(&new, write_usage(&usage.0, &usage.1))?;
    fs::rename(&new, &cache)?;
    Ok(with_prefix_include(usage, prefix))
}

/// Also the install's `include/` folder: packages often point only at a
/// subfolder (SDL2_mixer: `include/SDL2`), but code writes both
/// `#include "SDL_mixer.h"` and `#include <SDL2/SDL_mixer.h>`.
fn with_prefix_include(
    mut usage: (Prebuilt, Vec<String>),
    prefix: &Path,
) -> (Prebuilt, Vec<String>) {
    let include = prefix.join("include");
    let same = |p: &PathBuf| p == &include || p.canonicalize().ok() == include.canonicalize().ok();
    if include.is_dir() && !usage.0.includes.iter().any(same) {
        usage.0.includes.push(include);
    }
    usage
}

/// One `kind<TAB>value` line per item, in order.
fn write_usage(u: &Prebuilt, targets: &[String]) -> String {
    let mut s = String::new();
    for t in targets {
        s.push_str(&format!("target\t{t}\n"));
    }
    let paths = |kind: &str, list: &[PathBuf], s: &mut String| {
        for p in list {
            s.push_str(&format!("{kind}\t{}\n", p.display()));
        }
    };
    paths("include", &u.includes, &mut s);
    paths("lib", &u.libs, &mut s);
    for c in &u.cflags {
        s.push_str(&format!("cflag\t{c}\n"));
    }
    for l in &u.link {
        s.push_str(&format!("link\t{l}\n"));
    }
    s
}

fn read_usage(text: &str) -> Option<(Prebuilt, Vec<String>)> {
    let mut u = Prebuilt::default();
    let mut targets = Vec::new();
    for line in text.lines() {
        let (kind, value) = line.split_once('\t')?;
        match kind {
            "target" => targets.push(value.to_string()),
            "include" => u.includes.push(PathBuf::from(value)),
            "lib" => u.libs.push(PathBuf::from(value)),
            "cflag" => u.cflags.push(value.to_string()),
            "link" => u.link.push(value.to_string()),
            _ => return None,
        }
    }
    Some((u, targets))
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
                "cmake-v2",
                name,
                pin,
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
    let _lock = lock_build(&base, Some(name))?;
    // Another cxpm may have built it while this one waited.
    if pin.is_some() && done.exists() {
        return Ok(prefix);
    }
    eprintln!("  Building {name} (cmake)");
    let mut args = cmake::configure_args(
        &project.cfg,
        cmake::Role::Dependency,
        dep_prefixes,
        Some(&prefix),
        cfg!(windows) && !project.cfg.mingw,
    );
    args.push(crate::ninja::cmake_arg()?);
    args.extend(extra_args.iter().cloned());
    let program = crate::ninja::cmake_for(src)?;
    cmake::build_with(&program, src, &base.join("build"), &args, true, true).map_err(|e| {
        anyhow!(
            "dependency `{name}`: {e}\n  \
             If it tries to build tests or examples it doesn't ship, turn them off in \
             cxpm.toml, e.g. cmake-args = [\"-D<OPTION>=OFF\"]"
        )
    })?;
    if cfg!(windows) && !project.cfg.mingw {
        plain_lib_names(&prefix.join("lib"));
    }
    create_missing_include_dirs(&prefix);
    if cfg!(target_os = "macos") {
        frameworks_beside_lib(&prefix);
    }
    fs::write(&done, "")?;
    Ok(prefix)
}

/// Include folders a package's CMake files name that its install left out
/// (SFML 3's bundled HarfBuzz): created empty, since CMake refuses a package
/// that names a missing folder.
fn create_missing_include_dirs(prefix: &Path) {
    fn cmake_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                cmake_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "cmake") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for dir in ["lib/cmake", "lib64/cmake", "share/cmake"] {
        cmake_files(&prefix.join(dir), &mut files);
    }
    const MARK: &str = "${_IMPORT_PREFIX}/include/";
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for (at, _) in text.match_indices(MARK) {
            let rest = &text[at + MARK.len()..];
            let end = rest
                .find(|c: char| matches!(c, ';' | '"' | ')' | '>' | '$') || c.is_whitespace())
                .unwrap_or(rest.len());
            let folder = rest[..end].trim_end_matches('/');
            if !folder.is_empty() && !folder.split('/').any(|p| p == "..") {
                let _ = fs::create_dir_all(prefix.join("include").join(folder));
            }
        }
    }
}

/// macOS: frameworks a package installed into `lib/` (SFML 2's OpenAL), which
/// programs look for in `@rpath/../Frameworks`: `Frameworks` points at `lib`.
fn frameworks_beside_lib(prefix: &Path) {
    let lib = prefix.join("lib");
    let has_framework = fs::read_dir(&lib)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "framework"));
    let frameworks = prefix.join("Frameworks");
    #[cfg(unix)]
    if has_framework && !frameworks.exists() {
        let _ = std::os::unix::fs::symlink("lib", &frameworks);
    }
    #[cfg(not(unix))]
    let _ = (has_framework, frameworks);
}

/// Windows (Visual Studio libraries): static libraries named `X-static.lib`
/// (SDL2, to not clash with a DLL's import library a static-only build
/// doesn't have) also get the plain `X.lib`, the name old Find modules
/// look for.
fn plain_lib_names(lib: &Path) {
    let Ok(entries) = fs::read_dir(lib) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if let Some(base) = name.strip_suffix("-static.lib") {
            let plain = lib.join(format!("{base}.lib"));
            if !plain.exists() {
                let _ = fs::copy(&path, &plain);
            }
        }
    }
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
    use super::{
        Lockfile, Prebuilt, create_missing_include_dirs, dependencies_of, lock_build, normalize,
        read_usage, write_usage,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    #[cfg(unix)]
    #[test]
    fn frameworks_in_lib_are_found_beside_it() {
        use super::frameworks_beside_lib;
        let t = tempfile::tempdir().unwrap();
        let prefix = t.path();
        fs::create_dir_all(prefix.join("lib/OpenAL.framework/Versions/A")).unwrap();
        frameworks_beside_lib(prefix);
        assert!(
            prefix
                .join("Frameworks/OpenAL.framework/Versions/A")
                .is_dir()
        );
        // Nothing to do without frameworks.
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("lib")).unwrap();
        frameworks_beside_lib(t.path());
        assert!(!t.path().join("Frameworks").exists());
    }

    #[test]
    fn include_folders_a_package_names_are_created() {
        let t = tempfile::tempdir().unwrap();
        let prefix = t.path();
        let cmake = prefix.join("lib/cmake/SFML");
        fs::create_dir_all(&cmake).unwrap();
        fs::create_dir_all(prefix.join("include/freetype2")).unwrap();
        fs::write(
            cmake.join("SFMLStaticTargets.cmake"),
            "set_target_properties(freetype PROPERTIES\n  INTERFACE_INCLUDE_DIRECTORIES \
             \"${_IMPORT_PREFIX}/include/freetype2;${_IMPORT_PREFIX}/include/harfbuzz\"\n)\n\
             # ${_IMPORT_PREFIX}/include/../escape\n",
        )
        .unwrap();
        create_missing_include_dirs(prefix);
        assert!(prefix.join("include/harfbuzz").is_dir());
        assert!(!prefix.join("escape").exists());
    }

    #[test]
    fn usage_cache_round_trips() {
        let usage = Prebuilt {
            includes: vec![PathBuf::from("/p/include"), PathBuf::from("C:/my libs/inc")],
            libs: vec![PathBuf::from("/p/lib/libx.a")],
            cflags: vec!["-DX=1".into(), "-pthread".into()],
            link: vec!["/p/lib/libx.a".into(), "-lm".into()],
        };
        let targets = vec!["x::x".to_string()];
        assert_eq!(
            read_usage(&write_usage(&usage, &targets)),
            Some((usage, targets))
        );
        assert_eq!(read_usage("bogus line"), None);
    }

    #[test]
    fn dependencies_are_followed_all_the_way() {
        let lock: Lockfile = "version = 1\n\
             [[package]]\nname = \"a\"\nsource = \"x\"\ndependencies = [\"b\"]\n\
             [[package]]\nname = \"b\"\nsource = \"x\"\ndependencies = [\"c\"]\n\
             [[package]]\nname = \"c\"\nsource = \"x\"\n\
             [[package]]\nname = \"other\"\nsource = \"x\"\n"
            .parse()
            .unwrap();
        let of = |name| dependencies_of(&lock, name).into_iter().collect::<Vec<_>>();
        assert_eq!(of("a"), ["b", "c"]);
        assert_eq!(of("b"), ["c"]);
        assert!(of("other").is_empty());
    }

    #[test]
    fn one_build_at_a_time() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().join("lib-key");
        let first = lock_build(&base, Some("lib"))
            .unwrap()
            .expect("locks work here");
        let (tx, rx) = std::sync::mpsc::channel();
        let second = std::thread::spawn(move || {
            let lock = lock_build(&base, Some("lib")).unwrap();
            tx.send(()).unwrap();
            lock.is_some()
        });
        let wait = std::time::Duration::from_millis(300);
        assert!(rx.recv_timeout(wait).is_err(), "waits for the first");
        drop(first);
        assert!(second.join().unwrap());
    }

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
