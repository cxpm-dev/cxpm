//! `cxpm export cmake`: write a CMakeLists.txt equivalent to cxpm.toml, so a
//! project can be built with plain CMake (and nobody is locked in).

use crate::build::project_specs;
use crate::deps;
use crate::project::{BuildOpts, Project};
use anyhow::{Result, bail};
use cxpm_build::{Prebuilt, TargetKind};
use cxpm_manifest::{Backend, Dependency, DependencySource};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;

/// One dependency as CMake sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmakeDep {
    pub name: String,
    /// `find_package` name and targets, if known (from the registry recipe).
    pub package: Option<(String, Vec<String>)>,
    /// Only for tests.
    pub dev: bool,
    /// Needed by another dependency, not named in cxpm.toml: found only if
    /// that one didn't load it already.
    pub indirect: bool,
    /// Compile definitions code using it needs, per platform (`msvc`, ...).
    pub defines: Vec<(&'static str, String)>,
}

/// A target with its exact source files (relative to the project root).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmakeTarget {
    pub name: String,
    pub kind: TargetKind,
    pub sources: Vec<String>,
    pub include: Vec<String>,
}

pub fn export_cmake(force: bool) -> Result<()> {
    let project = Project::load(&BuildOpts::default(), vec![])?;
    if project.backend == Backend::Cmake {
        bail!("this project already builds with CMake (backend = \"cmake\")");
    }
    let path = project.root.join("CMakeLists.txt");
    if path.exists() && !force {
        bail!(
            "{} already exists (use --force to overwrite)",
            path.display()
        );
    }

    let installed = deps::install(&project, false)?;
    let registry = deps::registry(deps::Refresh::Never)?;
    let manifest = &project.manifest;
    let all: Vec<(&String, &Dependency, bool)> = manifest
        .dependencies
        .iter()
        .map(|(n, d)| (n, d, false))
        .chain(manifest.dev_dependencies.iter().map(|(n, d)| (n, d, true)))
        .collect();
    // cxpm libraries and header-only dependencies get a generated CMake
    // package (as for `backend = "cmake"` projects).
    let generated = crate::packages::generate(&project, &installed)?;
    let generated_targets = |name: &str| -> Option<Vec<String>> {
        if installed.header_only.iter().any(|(n, _)| n == name) {
            return Some(vec![format!("{name}::{name}")]);
        }
        let libs: Vec<String> = installed
            .native
            .iter()
            .filter(|s| s.package.as_deref() == Some(name))
            .map(|s| format!("{name}::{}", s.name))
            .collect();
        (!libs.is_empty()).then_some(libs)
    };
    let lock: Option<cxpm_resolve::Lockfile> = fs::read_to_string(&project.lock)
        .ok()
        .and_then(|t| t.parse().ok());
    // The locked registry release of a dependency.
    let release_of = |name: &str| {
        lock.as_ref()
            .and_then(|l| l.find(name))
            .and_then(|p| p.source.strip_prefix("registry+")?.rsplit_once('@'))
            .and_then(|(_, v)| registry.get(name)?.release(&v.parse().ok()?))
    };
    let mut deps: Vec<CmakeDep> = all
        .into_iter()
        .map(|(name, dep, dev)| CmakeDep {
            name: name.clone(),
            package: match &dep.source {
                // Targets from the recipe, or the ones cxpm found when it
                // built the package.
                DependencySource::Registry { .. } => registry.get(name).and_then(|p| {
                    let targets = if p.cmake_targets.is_empty() {
                        installed.cmake_targets.get(name).cloned()?
                    } else {
                        p.cmake_targets.clone()
                    };
                    Some((p.cmake_find(release_of(name))?, targets))
                }),
                _ => None,
            }
            // CONFIG: find cxpm's generated package, never a CMake find
            // module with a similar name (FindSQLite3 matches `sqlite3` on
            // Windows and macOS, whose file names ignore case).
            .or_else(|| generated_targets(name).map(|t| (format!("{name} CONFIG"), t))),
            dev,
            indirect: false,
            defines: Vec::new(),
        })
        .collect();

    // Libraries the dependencies need, linked too (after them): some
    // packages lose that link when installed static (SDL2_ttf -> SDL2).
    let mut indirect: Vec<(&String, &Vec<String>)> = installed
        .cmake_targets
        .iter()
        .filter(|(name, _)| !deps.iter().any(|d| &d.name == *name))
        .collect();
    indirect.sort();
    for (name, linked) in indirect {
        let Some(p) = registry.get(name) else {
            continue;
        };
        let Some(find) = p.cmake_find(release_of(name)) else {
            continue;
        };
        let targets = if p.cmake_targets.is_empty() {
            linked.clone()
        } else {
            p.cmake_targets.clone()
        };
        deps.push(CmakeDep {
            name: name.clone(),
            package: Some((find, targets)),
            dev: false,
            indirect: true,
            defines: Vec::new(),
        });
    }

    // The same for those cxpm compiles or that are header-only (GLU, which
    // freeglut's header includes): their generated packages.
    let mut generated_indirect: Vec<&str> = installed
        .native
        .iter()
        .filter_map(|s| s.package.as_deref())
        .chain(installed.header_only.iter().map(|(n, _)| n.as_str()))
        .collect();
    generated_indirect.sort();
    generated_indirect.dedup();
    for name in generated_indirect {
        if deps.iter().any(|d| d.name == name) {
            continue;
        }
        if let Some(targets) = generated_targets(name) {
            deps.push(CmakeDep {
                name: name.to_string(),
                package: Some((format!("{name} CONFIG"), targets)),
                dev: false,
                indirect: true,
                defines: Vec::new(),
            });
        }
    }

    // Definitions from the recipes (SDL2 on Windows clang), per platform.
    for d in &mut deps {
        if let Some(r) = release_of(&d.name) {
            d.defines = r.defines_by_platform();
        }
    }

    // Resolve the source globs to exact files, the way a build would.
    let specs = project_specs(&project)?;
    let plan = cxpm_build::plan(
        &project.root,
        &specs,
        &Prebuilt::default(),
        &project.cfg,
        &project.cxx,
    )?;
    let targets: Vec<CmakeTarget> = specs
        .iter()
        .zip(&plan.targets)
        .map(|(spec, planned)| CmakeTarget {
            name: spec.name.clone(),
            kind: spec.kind,
            // `/` even on Windows: CMake reads `\` as an escape character.
            sources: planned
                .sources
                .iter()
                .map(|s| cxpm_build::path_text(s))
                .collect(),
            include: spec.include.clone(),
        })
        .collect();

    let text = cmake_lists(
        &manifest.package.name,
        &manifest.package.version,
        &manifest.package.std,
        &targets,
        &deps,
        &manifest
            .targets
            .values()
            .flat_map(|t| t.link.iter().cloned())
            .collect::<Vec<_>>(),
    );
    fs::write(&path, text)?;
    eprintln!("  Wrote {}", path.display());
    for d in deps.iter().filter(|d| d.package.is_none()) {
        eprintln!(
            "  warning: add find_package for `{}` by hand (cxpm doesn't know its CMake name); \
             see the TODO in CMakeLists.txt",
            d.name
        );
    }
    let prefixes: Vec<String> = installed
        .cmake_prefixes
        .iter()
        .chain(&generated)
        .map(|p| p.display().to_string())
        .collect();
    eprintln!("  Build it with plain CMake:");
    let mut command = "cmake -S . -B build-cmake -G Ninja".to_string();
    if let Some(ninja) = crate::ninja::managed_if_needed() {
        let _ = write!(
            command,
            " -DCMAKE_MAKE_PROGRAM=\"{}\"",
            cxpm_build::path_text(&ninja)
        );
    }
    if !prefixes.is_empty() {
        let _ = write!(command, " -DCMAKE_PREFIX_PATH=\"{}\"", prefixes.join(";"));
    }
    println!("{command}");
    if !prefixes.is_empty() {
        eprintln!(
            "  Libraries come from cxpm's folder (CMAKE_PREFIX_PATH). Without cxpm, install them \
             another way (your system's packages, vcpkg) and leave it out."
        );
    }
    Ok(())
}

/// The CMakeLists.txt text. Pure, so it is snapshot-tested.
///
/// Mirrors cxpm's rules: every library's include dirs are visible to every
/// target, binaries and tests link every library, and dependencies are linked
/// to everything (dev-dependencies to tests only).
pub fn cmake_lists(
    name: &str,
    version: &str,
    std: &str,
    targets: &[CmakeTarget],
    deps: &[CmakeDep],
    links: &[String],
) -> String {
    let mut s = String::new();
    let numeric_version: String = version
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let _ = writeln!(s, "# Generated by `cxpm export cmake` from cxpm.toml.");
    let _ = writeln!(
        s,
        "# Dependencies are found with find_package: point CMAKE_PREFIX_PATH at them."
    );
    let _ = writeln!(s, "cmake_minimum_required(VERSION 3.16)");
    if numeric_version.is_empty() {
        let _ = writeln!(s, "project({name} LANGUAGES CXX)");
    } else {
        let _ = writeln!(s, "project({name} VERSION {numeric_version} LANGUAGES CXX)");
    }
    let _ = writeln!(
        s,
        "\nset(CMAKE_CXX_STANDARD {})",
        std.trim_start_matches("c++")
    );
    let _ = writeln!(s, "set(CMAKE_CXX_STANDARD_REQUIRED ON)");
    let _ = writeln!(
        s,
        "# Windows (MSVC libraries): use the release runtime in every build, like the\n\
         # dependencies cxpm built, so Debug builds link with them.\n\
         set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)"
    );
    let _ = writeln!(
        s,
        "# The libraries cxpm built are static; FindZLIB only finds static zlib\n\
         # (zs.lib on Windows) when asked for it. macOS's own zlib is shared only.\n\
         if(NOT APPLE)\n  set(ZLIB_USE_STATIC_LIBS ON)\nendif()"
    );
    if deps.iter().any(|d| d.name == "sfml") {
        let _ = writeln!(
            s,
            "# SFML's package looks for shared libraries unless told (cxpm built static ones).\n\
             set(SFML_STATIC_LIBRARIES ON)"
        );
    }
    let mut defines: Vec<&(&str, String)> = Vec::new();
    for d in deps {
        for pd in &d.defines {
            if !defines.contains(&pd) {
                defines.push(pd);
            }
        }
    }
    for (platform, define) in defines {
        let condition = match *platform {
            "windows" => "WIN32",
            "macos" => "APPLE",
            "linux" => "CMAKE_SYSTEM_NAME STREQUAL \"Linux\"",
            "mingw" => "MINGW",
            _ => "WIN32 AND NOT MINGW",
        };
        let _ = writeln!(
            s,
            "if({condition})\n  add_compile_definitions({define})\nendif()"
        );
    }

    // Packages cxpm.toml names (sorted), then the ones they need, each
    // guarded by its first target: the package that needs it may have
    // loaded it already, and CMake's package files refuse a second load.
    let mut packages: BTreeMap<&str, ()> = BTreeMap::new();
    let mut indirect: Vec<(&str, &[String])> = Vec::new();
    let mut todo = Vec::new();
    for d in deps {
        match &d.package {
            Some((pkg, targets)) if d.indirect => {
                if !targets.is_empty() {
                    indirect.push((pkg, targets));
                }
            }
            Some((pkg, _)) => {
                packages.insert(pkg, ());
            }
            None => todo.push(&d.name),
        }
    }
    if !packages.is_empty() || !todo.is_empty() {
        s.push('\n');
    }
    if !packages.is_empty() {
        // Some packages use Threads::Threads without loading it (angelscript).
        let _ = writeln!(s, "find_package(Threads)");
        // Like cxpm: each dependency's include/ folder is visible too
        // (`#include <SDL2/SDL_mixer.h>` as well as "SDL_mixer.h").
        let _ = writeln!(
            s,
            "foreach(cxpm_prefix IN LISTS CMAKE_PREFIX_PATH)\n  \
             if(EXISTS \"${{cxpm_prefix}}/include\")\n    \
             include_directories(SYSTEM \"${{cxpm_prefix}}/include\")\n  \
             endif()\nendforeach()"
        );
    }
    for pkg in packages.keys() {
        let _ = writeln!(
            s,
            "find_package({})",
            cxpm_build::cmake::find_package_args(pkg)
        );
    }
    for (pkg, targets) in indirect {
        let guard: Vec<String> = targets.iter().map(|t| format!("NOT TARGET {t}")).collect();
        let _ = writeln!(
            s,
            "if({})\n  find_package({})\nendif()",
            guard.join(" AND "),
            cxpm_build::cmake::find_package_args(pkg)
        );
    }
    if !packages.is_empty() {
        s.push_str(cxpm_build::cmake::LOAD_MISSING_PACKAGES);
    }
    for name in todo {
        let _ = writeln!(
            s,
            "# TODO: find_package(...) for `{name}` and add its targets to target_link_libraries below."
        );
    }

    let dep_targets = |dev: bool| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for d in deps.iter().filter(|d| dev || !d.dev) {
            for t in d.package.iter().flat_map(|(_, t)| t) {
                // A library another one needs: link it only if loaded.
                let t = if d.indirect {
                    format!("$<TARGET_NAME_IF_EXISTS:{t}>")
                } else {
                    t.clone()
                };
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
        out
    };
    let shared_includes: Vec<&str> = targets
        .iter()
        .filter(|t| t.kind == TargetKind::Lib)
        .flat_map(|t| t.include.iter().map(String::as_str))
        .collect();
    let libs: Vec<&str> = targets
        .iter()
        .filter(|t| t.kind == TargetKind::Lib)
        .map(|t| t.name.as_str())
        .collect();
    let mut testing_enabled = false;

    for t in targets {
        let cmake_name = match t.kind {
            TargetKind::Test => format!("test_{}", t.name),
            _ => t.name.clone(),
        };
        if t.kind == TargetKind::Test && !testing_enabled {
            let _ = writeln!(s, "\nenable_testing()");
            testing_enabled = true;
        }
        let sources: String = t.sources.iter().map(|f| format!("\n  {f}")).collect();
        match t.kind {
            TargetKind::Lib => {
                let _ = writeln!(s, "\nadd_library({cmake_name} STATIC{sources}\n)");
            }
            TargetKind::Bin | TargetKind::Test => {
                let _ = writeln!(s, "\nadd_executable({cmake_name}{sources}\n)");
            }
        }
        let mut includes: Vec<&str> = t.include.iter().map(String::as_str).collect();
        for inc in &shared_includes {
            if !includes.contains(inc) {
                includes.push(inc);
            }
        }
        if !includes.is_empty() {
            let _ = writeln!(
                s,
                "target_include_directories({cmake_name} PRIVATE {})",
                includes.join(" ")
            );
        }
        let mut link: Vec<String> = Vec::new();
        if t.kind != TargetKind::Lib {
            link.extend(libs.iter().map(|l| l.to_string()));
        }
        link.extend(dep_targets(t.kind == TargetKind::Test));
        if t.kind != TargetKind::Lib {
            // `link = [...]`: prebuilt files in the project, system libraries.
            for entry in links {
                let entry = entry.trim();
                if crate::links::is_file(entry) {
                    link.push(format!(
                        "\"${{CMAKE_CURRENT_SOURCE_DIR}}/{}\"",
                        entry.replace('\\', "/")
                    ));
                } else if !entry.is_empty() {
                    link.push(entry.strip_prefix("-l").unwrap_or(entry).to_string());
                }
            }
        }
        if !link.is_empty() {
            let _ = writeln!(
                s,
                "target_link_libraries({cmake_name} PRIVATE {})",
                link.join(" ")
            );
        }
        if t.kind == TargetKind::Test {
            let _ = writeln!(s, "add_test(NAME {} COMMAND {cmake_name})", t.name);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str, kind: TargetKind, sources: &[&str], include: &[&str]) -> CmakeTarget {
        CmakeTarget {
            name: name.into(),
            kind,
            sources: sources.iter().map(|s| s.to_string()).collect(),
            include: include.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn full_project_snapshot() {
        let targets = [
            target(
                "mathlib",
                TargetKind::Lib,
                &["lib/add.cpp", "lib/mul.cpp"],
                &["lib/include"],
            ),
            target("calc", TargetKind::Bin, &["src/main.cpp"], &[]),
            target("add", TargetKind::Test, &["tests/add.cpp"], &[]),
            target("mul", TargetKind::Test, &["tests/mul.cpp"], &[]),
        ];
        let deps = [
            CmakeDep {
                name: "fmt".into(),
                package: Some(("fmt".into(), vec!["fmt::fmt".into()])),
                dev: false,
                indirect: false,
                defines: Vec::new(),
            },
            CmakeDep {
                name: "catch2".into(),
                package: Some(("Catch2".into(), vec!["Catch2::Catch2WithMain".into()])),
                dev: true,
                indirect: false,
                defines: Vec::new(),
            },
            CmakeDep {
                name: "mylib".into(),
                package: None,
                dev: false,
                indirect: false,
                defines: Vec::new(),
            },
        ];
        insta::assert_snapshot!(cmake_lists(
            "calc",
            "0.2.0-beta",
            "c++23",
            &targets,
            &deps,
            &[]
        ));
    }

    #[test]
    fn minimal_project_has_no_extras() {
        let out = cmake_lists(
            "hello",
            "1.0",
            "c++20",
            &[target("hello", TargetKind::Bin, &["src/main.cpp"], &[])],
            &[],
            &[],
        );
        assert!(
            !out.contains("find_package(") && !out.contains("enable_testing"),
            "{out}"
        );
        assert!(
            out.contains("add_executable(hello\n  src/main.cpp\n)"),
            "{out}"
        );
    }

    #[test]
    fn prebuilt_and_system_libraries() {
        let out = cmake_lists(
            "game",
            "1.0",
            "c++17",
            &[target("game", TargetKind::Bin, &["main.cpp"], &["include"])],
            &[],
            &[
                "libs/glfw/lib/libglfw3.a".into(),
                "opengl32".into(),
                "-lgdi32".into(),
            ],
        );
        assert!(
            out.contains(
                "target_link_libraries(game PRIVATE \"${CMAKE_CURRENT_SOURCE_DIR}/libs/glfw/lib/libglfw3.a\" opengl32 gdi32)"
            ),
            "{out}"
        );
    }

    #[test]
    fn recipe_defines_per_platform() {
        let dep = CmakeDep {
            name: "sdl2".into(),
            package: Some(("SDL2".into(), vec!["SDL2::SDL2-static".into()])),
            dev: false,
            indirect: false,
            defines: vec![("msvc", "__PRFCHWINTRIN_H".into())],
        };
        let out = cmake_lists(
            "game",
            "1.0",
            "c++17",
            &[target("game", TargetKind::Bin, &["main.cpp"], &[])],
            &[dep],
            &[],
        );
        assert!(
            out.contains(
                "if(WIN32 AND NOT MINGW)\n  add_compile_definitions(__PRFCHWINTRIN_H)\nendif()"
            ),
            "{out}"
        );
    }
}
