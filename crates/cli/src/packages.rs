//! Lets CMake use dependencies that aren't CMake packages: for
//! `backend = "cmake"` projects, and for `cxpm export cmake`. cxpm libraries are built by cxpm's own ninja build; then every
//! such dependency gets a generated `<name>-config.cmake`, so the project's
//! CMakeLists.txt can `find_package(<name>)` and link `<name>::<target>`.
//!
//! Everything lives in `build/<profile>/cxpm-deps/`; its `prefix/` folder goes
//! on `CMAKE_PREFIX_PATH`.

use crate::deps::Deps;
use crate::project::{Project, write_if_changed};
use anyhow::{Result, anyhow, bail};
use cxpm_build::{TargetKind, path_text};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// One generated CMake target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The target's name after `<package>::`.
    pub name: String,
    /// The static library; `None` for header-only (an INTERFACE target).
    pub library: Option<PathBuf>,
    /// Libraries and link flags it needs, in link order.
    pub link: Vec<String>,
}

/// What every generated target passes on to its users, like cxpm's native
/// rule that every library's include dirs are visible to every target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    pub includes: Vec<PathBuf>,
    pub cflags: Vec<String>,
}

/// Build the cxpm-library dependencies and write a CMake package for every
/// dependency that isn't one already. Returns the prefix to add to
/// `CMAKE_PREFIX_PATH`, or `None` when there is nothing to generate.
pub fn generate(project: &Project, deps: &Deps) -> Result<Option<PathBuf>> {
    let dir = project.build_dir().join("cxpm-deps");
    if deps.native.is_empty() && deps.header_only.is_empty() {
        // Packages of removed dependencies must not be found anymore.
        let prefix = dir.join("prefix");
        if prefix.exists() {
            fs::remove_dir_all(&prefix)
                .map_err(|e| anyhow!("removing {}: {e}", prefix.display()))?;
        }
        return Ok(None);
    }
    let absolute = |p: &Path| project.root.join(p);

    // Library targets, dependents first. Roots of path dependencies may be
    // relative to the project; make them absolute for the build in `dir`.
    let specs: Vec<_> = deps
        .native
        .iter()
        .cloned()
        .map(|mut s| {
            s.root = absolute(&s.root);
            s
        })
        .collect();
    let mut prebuilt = deps.prebuilt.clone();
    prebuilt.includes = prebuilt.includes.iter().map(|p| absolute(p)).collect();

    let mut libraries = Vec::new();
    let mut usage = Usage {
        includes: Vec::new(),
        cflags: prebuilt.cflags.clone(),
    };
    if !specs.is_empty() {
        // Plain libraries a CMake target can link: no sanitizers (the project
        // isn't instrumented), position-independent for shared libraries, and
        // no backend arguments (those are CMake's).
        let mut cfg = project.cfg.clone();
        cfg.sanitize = false;
        cfg.extra_args = if cfg!(windows) {
            vec![]
        } else {
            vec!["-fPIC".into()]
        };
        let mut plan = cxpm_build::plan(&dir, &specs, &prebuilt, &cfg, &project.cxx)?;
        plan.cc = project.cc.clone();
        let ninja_file = plan.build_dir.join("build.ninja");
        fs::create_dir_all(dir.join(&plan.build_dir))?;
        write_if_changed(&dir.join(&ninja_file), &cxpm_build::generate_ninja(&plan))?;
        let status = Command::new(crate::ninja::path()?)
            .current_dir(&dir)
            .arg("-f")
            .arg(&ninja_file)
            .stdout(std::io::stderr())
            .status()
            .map_err(|e| anyhow::Error::new(e).context("running ninja"))?;
        if !status.success() {
            bail!("building the dependencies failed");
        }
        for (spec, planned) in specs.iter().zip(&plan.targets) {
            debug_assert_eq!(planned.kind, TargetKind::Lib);
            for inc in &spec.include {
                push_new(&mut usage.includes, spec.root.join(inc));
            }
            libraries.push((spec, dir.join(&planned.output)));
        }
    }
    for inc in &prebuilt.includes {
        push_new(&mut usage.includes, inc.clone());
    }

    // Package name -> targets, in dependency order.
    let mut packages: Vec<(String, Vec<Imported>)> = Vec::new();
    for (i, (spec, library)) in libraries.iter().enumerate() {
        let package = spec.package.clone().unwrap_or_default();
        let mut link: Vec<String> = libraries[i + 1..]
            .iter()
            .map(|(_, l)| path_text(l))
            .collect();
        link.extend(prebuilt.link.iter().cloned());
        let target = Imported {
            name: spec.name.clone(),
            library: Some(library.clone()),
            link,
        };
        match packages.iter_mut().find(|(n, _)| *n == package) {
            Some((_, targets)) => targets.push(target),
            None => packages.push((package, vec![target])),
        }
    }
    for (name, _) in &deps.header_only {
        packages.push((
            name.clone(),
            vec![Imported {
                name: name.clone(),
                library: None,
                // System libraries its recipe names (CMake takes `ws2_32`).
                link: deps.system_links.get(name).cloned().unwrap_or_default(),
            }],
        ));
    }

    let prefix = dir.join("prefix");
    let configs = prefix.join("lib").join("cmake");
    fs::create_dir_all(&configs)?;
    // Drop packages of removed dependencies, so `find_package` stops finding them.
    for entry in fs::read_dir(&configs)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !packages.iter().any(|(p, _)| p.to_lowercase() == name) {
            fs::remove_dir_all(entry.path())
                .map_err(|e| anyhow!("removing {}: {e}", entry.path().display()))?;
        }
    }
    for (name, targets) in &packages {
        let lower = name.to_lowercase();
        let file = configs.join(&lower).join(format!("{lower}-config.cmake"));
        fs::create_dir_all(file.parent().unwrap())?;
        write_if_changed(&file, &config_text(name, targets, &usage))?;
    }
    Ok(Some(prefix))
}

fn push_new(list: &mut Vec<PathBuf>, p: PathBuf) {
    if !list.contains(&p) {
        list.push(p);
    }
}

/// The text of `<name>-config.cmake`. Pure, so it is snapshot-tested.
pub fn config_text(package: &str, targets: &[Imported], usage: &Usage) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# Generated by cxpm for the dependency `{package}`. Don't edit: cxpm rewrites it."
    );
    let includes: Vec<String> = usage.includes.iter().map(|p| path_text(p)).collect();
    for t in targets {
        let full = format!("{package}::{}", t.name);
        let _ = writeln!(s, "if(NOT TARGET {full})");
        let mut props: Vec<(&str, String)> = Vec::new();
        match &t.library {
            Some(lib) => {
                let _ = writeln!(s, "  add_library({full} STATIC IMPORTED)");
                props.push(("IMPORTED_LOCATION", path_text(lib)));
            }
            None => {
                let _ = writeln!(s, "  add_library({full} INTERFACE IMPORTED)");
            }
        }
        if !includes.is_empty() {
            props.push(("INTERFACE_INCLUDE_DIRECTORIES", includes.join(";")));
        }
        if !usage.cflags.is_empty() {
            props.push(("INTERFACE_COMPILE_OPTIONS", usage.cflags.join(";")));
        }
        if !t.link.is_empty() {
            props.push(("INTERFACE_LINK_LIBRARIES", t.link.join(";")));
        }
        if !props.is_empty() {
            let _ = writeln!(s, "  set_target_properties({full} PROPERTIES");
            for (key, value) in &props {
                let _ = writeln!(s, "    {key} \"{}\"", quote(value));
            }
            let _ = writeln!(s, "  )");
        }
        let _ = writeln!(s, "endif()");
    }
    s
}

/// Escape for a CMake quoted argument.
fn quote(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_and_header_only_configs() {
        let usage = Usage {
            includes: vec![
                PathBuf::from("/store/textlib/include"),
                PathBuf::from("/store/greet/include"),
            ],
            cflags: vec!["-DGREET_LOUD".into()],
        };
        let lib = config_text(
            "textlib",
            &[Imported {
                name: "textlib".into(),
                library: Some(PathBuf::from("/b/deps/textlib/libtextlib.a")),
                link: vec!["/b/deps/greet/libgreet.a".into(), "-pthread".into()],
            }],
            &usage,
        );
        insta::assert_snapshot!(lib);
        let header_only = config_text(
            "greet",
            &[Imported {
                name: "greet".into(),
                library: None,
                link: vec![],
            }],
            &Usage {
                includes: vec![PathBuf::from("/store/greet/include")],
                cflags: vec![],
            },
        );
        insta::assert_snapshot!(header_only);
    }

    #[test]
    fn quotes_cmake_special_characters() {
        assert_eq!(quote(r#"-DX="a\b" $ENV"#), r#"-DX=\"a\\b\" \$ENV"#);
    }
}
