use crate::config::BuildConfig;
use crate::native::{self, Flags};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Bin,
    Lib,
    /// A test program: linked like `Bin`, but only built by `cxpm test`.
    Test,
}

/// A target as the user described it (source globs, not yet expanded).
#[derive(Debug, Clone)]
pub struct TargetSpec {
    pub name: String,
    pub kind: TargetKind,
    /// Directory the globs and include dirs are relative to. Empty for the
    /// project itself; an absolute store path for a cxpm dependency.
    pub root: PathBuf,
    /// The dependency this target comes from, or None for the project.
    pub package: Option<String>,
    pub sources: Vec<String>,
    pub include: Vec<String>,
}

/// Already-built dependencies (CMake builds, header-only libraries).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prebuilt {
    pub includes: Vec<PathBuf>,
    /// Library files to relink against when they change.
    pub libs: Vec<PathBuf>,
    /// Extra compile flags every target needs (e.g. `-DSPDLOG_FMT_EXTERNAL`).
    pub cflags: Vec<String>,
    /// Link arguments in order, dependents before dependencies: library
    /// paths and `-L`/`-l` flags (e.g. `/x/lib/libmath.a -L/y/lib -lfmt -pthread`).
    pub link: Vec<String>,
}

/// A target with concrete files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedTarget {
    pub name: String,
    pub kind: TargetKind,
    pub root: PathBuf,
    /// Relative to `root`.
    pub sources: Vec<PathBuf>,
    /// Every include dir this target compiles with.
    pub include: Vec<PathBuf>,
    pub obj_dir: PathBuf,
    pub output: PathBuf,
    /// The project's own code compiles with [`WARNINGS`]; dependencies don't.
    pub warnings: bool,
}

/// Warnings for the project's own code (not its dependencies').
pub const WARNINGS: &[&str] = &["-Wall", "-Wextra"];

/// Everything needed to write a ninja file. Relative paths are relative to
/// the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub cxx: String,
    /// The C compiler, for `.c` sources (see [`c_compiler`]).
    pub cc: String,
    /// Extra flags for C sources only (see [`old_c_flags`]).
    pub c_only: Vec<String>,
    pub build_dir: PathBuf,
    pub flags: Flags,
    pub targets: Vec<PlannedTarget>,
    /// Prebuilt library files every binary depends on (for relinking).
    pub extra_libs: Vec<PathBuf>,
    /// Prebuilt link arguments every binary uses, after the planned libraries.
    pub extra_link: Vec<String>,
    /// Wrap libraries in `--start-group`/`--end-group` so their order doesn't
    /// matter (GNU ld). Not needed (or supported) on macOS and Windows.
    pub link_group: bool,
    /// Build for Windows: `.exe` names, Windows command-line quoting.
    pub windows: bool,
    /// Windows with MinGW: `ar` instead of `llvm-ar`, GNU linker.
    pub mingw: bool,
}

/// One compiler call, for `compile_commands.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub file: PathBuf,
    pub output: PathBuf,
    pub arguments: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("target `{target}`: invalid source pattern `{pattern}`: {msg}")]
    BadPattern {
        target: String,
        pattern: String,
        msg: String,
    },
    #[error("target `{target}`: no source files match {patterns}")]
    NoSources { target: String, patterns: String },
    #[error("path is not valid UTF-8: {0}")]
    NonUtf8Path(PathBuf),
}

/// A path as text for generated files. On Windows, `/` separators: every tool
/// cxpm calls accepts them, and it keeps output the same on every OS.
pub fn path_text(p: &Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.into_owned()
    }
}

impl PlannedTarget {
    pub fn input_for(&self, source: &Path) -> PathBuf {
        self.root.join(source)
    }

    pub fn object_for(&self, source: &Path) -> PathBuf {
        let mut file = source.as_os_str().to_owned();
        file.push(".o");
        self.obj_dir.join(file)
    }
}

/// Flags that keep C code written for older compilers building. GCC 14 and
/// clang 16 turned some old C into errors (`return 1;` in a void function,
/// calls to undeclared functions, mixed pointer types); these make them
/// warnings again. GCC takes `-fpermissive` (older GCC only warns that it's
/// for C++); clang ignores that and needs each one named.
pub fn old_c_flags(clang: bool) -> Vec<String> {
    let flags: &[&str] = if clang {
        &[
            "-Wno-unknown-warning-option",
            "-Wno-error=incompatible-pointer-types",
            "-Wno-error=int-conversion",
            "-Wno-error=implicit-function-declaration",
            "-Wno-error=implicit-int",
            "-Wno-error=return-mismatch",
        ]
    } else {
        &["-fpermissive"]
    };
    flags.iter().map(|f| f.to_string()).collect()
}

/// The C compiler that goes with a C++ compiler: `clang++` -> `clang`,
/// `g++-14` -> `gcc-14`, `c++` -> `cc`. Callers let `$CC` override it.
pub fn c_compiler(cxx: &str) -> String {
    let (dir, file) = match cxx.rfind(['/', '\\']) {
        Some(i) => cxx.split_at(i + 1),
        None => ("", cxx),
    };
    let file = if let Some(rest) = file.strip_prefix("clang++") {
        format!("clang{rest}")
    } else if let Some((before, after)) = file.split_once("g++") {
        format!("{before}gcc{after}")
    } else if let Some((before, after)) = file.split_once("c++") {
        format!("{before}cc{after}")
    } else {
        file.to_string()
    };
    format!("{dir}{file}")
}

/// Whether `source` is C (compiled with the C compiler), not C++.
pub fn is_c_source(source: &Path) -> bool {
    source.extension().is_some_and(|e| e == "c")
}

impl Plan {
    /// Compile flags for C sources: the C++ ones without the C++ standard.
    pub fn c_cflags(&self) -> Vec<String> {
        self.flags
            .cflags
            .iter()
            .filter(|f| !f.starts_with("-std=c++") && !f.starts_with("-std=gnu++"))
            .chain(&self.c_only)
            .cloned()
            .collect()
    }

    /// Planned libraries in link order (project first, then dependencies).
    pub fn lib_outputs(&self) -> impl Iterator<Item = &Path> {
        self.targets
            .iter()
            .filter(|t| t.kind == TargetKind::Lib)
            .map(|t| t.output.as_path())
    }

    /// The compiler calls ninja will make, for `compile_commands.json`.
    /// Must stay in sync with the `cxx` rule in `ninja.rs`.
    pub fn compile_invocations(&self) -> Vec<Invocation> {
        let mut out = Vec::new();
        for t in &self.targets {
            for src in &t.sources {
                let input = t.input_for(src);
                let obj = t.object_for(src);
                let mut args = if is_c_source(src) {
                    let mut a = vec![self.cc.clone()];
                    a.extend(self.c_cflags());
                    a
                } else {
                    let mut a = vec![self.cxx.clone()];
                    a.extend(self.flags.cflags.iter().cloned());
                    a
                };
                if t.warnings {
                    args.extend(WARNINGS.iter().map(|w| w.to_string()));
                }
                args.extend(t.include.iter().map(|i| format!("-I{}", path_text(i))));
                args.extend(["-c".into(), path_text(&input), "-o".into(), path_text(&obj)]);
                out.push(Invocation {
                    file: input,
                    output: obj,
                    arguments: args,
                });
            }
        }
        out
    }
}

/// Expand each target's source globs and build a [`Plan`].
///
/// Rules: every binary links every library (project and dependencies), and
/// every library's include dirs are visible to every target. Pass project
/// targets first, then dependency targets with dependents before dependencies.
pub fn plan(
    project_root: &Path,
    specs: &[TargetSpec],
    prebuilt: &Prebuilt,
    cfg: &BuildConfig,
    cxx: &str,
) -> Result<Plan, PlanError> {
    let windows = cfg!(windows);
    let build_dir = PathBuf::from("build").join(cfg.profile.dir_name());

    let mut shared_includes: Vec<PathBuf> = Vec::new();
    let add_include = |list: &mut Vec<PathBuf>, p: PathBuf| {
        if !list.contains(&p) {
            list.push(p);
        }
    };
    for spec in specs.iter().filter(|s| s.kind == TargetKind::Lib) {
        for inc in &spec.include {
            add_include(&mut shared_includes, spec.root.join(inc));
        }
    }
    for inc in &prebuilt.includes {
        add_include(&mut shared_includes, inc.clone());
    }

    let mut targets = Vec::with_capacity(specs.len());
    for spec in specs {
        let sources = expand_sources(&project_root.join(&spec.root), spec)?;
        let mut include: Vec<PathBuf> = spec.include.iter().map(|i| spec.root.join(i)).collect();
        for inc in &shared_includes {
            add_include(&mut include, inc.clone());
        }
        let (obj_dir, out_dir) = match &spec.package {
            None if spec.kind == TargetKind::Test => (
                build_dir.join("obj").join("tests").join(&spec.name),
                build_dir.join("tests"),
            ),
            None => (build_dir.join("obj").join(&spec.name), build_dir.clone()),
            Some(pkg) => (
                build_dir
                    .join("obj")
                    .join("deps")
                    .join(pkg)
                    .join(&spec.name),
                build_dir.join("deps").join(pkg),
            ),
        };
        let output = match spec.kind {
            TargetKind::Bin | TargetKind::Test => out_dir.join(format!(
                "{}{}",
                spec.name,
                if windows { ".exe" } else { "" }
            )),
            TargetKind::Lib => out_dir.join(format!("lib{}.a", spec.name)),
        };
        targets.push(PlannedTarget {
            name: spec.name.clone(),
            kind: spec.kind,
            root: spec.root.clone(),
            sources,
            include,
            obj_dir,
            output,
            warnings: spec.package.is_none(),
        });
    }

    Ok(Plan {
        cxx: cxx.to_string(),
        cc: c_compiler(cxx),
        c_only: Vec::new(),
        build_dir,
        flags: {
            let mut f = native::translate(cfg);
            if cfg!(target_os = "macos") {
                // Apple's C++ library (libc++) deletes what C++20 removed
                // (std::result_of, ...); Linux's keeps it. Keep it here too.
                f.cflags
                    .push("-D_LIBCPP_ENABLE_CXX20_REMOVED_TYPE_TRAITS".into());
            }
            if windows && cfg.mingw {
                // Put gcc's runtime (libstdc++, libgcc, winpthread) inside the
                // program, so it runs on machines without MinGW installed.
                if !f.ldflags.iter().any(|l| l == "-static") {
                    f.ldflags.push("-static".into());
                }
            } else if windows {
                // Use the DLL C runtime (/MD), like CMake-built dependencies.
                f.cflags.push("-fms-runtime-lib=dll".into());
                // Microsoft's C++ library deletes what C++20 removed
                // (std::result_of, ...); MinGW's and Linux's keep it. Keep
                // it here too, so older code builds the same everywhere.
                f.cflags.push("-D_HAS_FEATURES_REMOVED_IN_CXX20=1".into());
                if f.cflags.iter().any(|c| c.starts_with("-fsanitize=")) {
                    // Microsoft's C++ library refuses to link AddressSanitizer
                    // code with code built without it (the dependencies)
                    // unless its container annotations are off.
                    f.cflags.push("-D_DISABLE_STL_ANNOTATION".into());
                    // The link step must pick the DLL sanitizer runtime too;
                    // the static one clashes with the DLL C runtime (malloc).
                    // clang's driver decides by `/MD` or `-D_DLL` (only
                    // read, so silence its "unused argument" warning).
                    f.ldflags.extend([
                        "-fms-runtime-lib=dll".into(),
                        "-D_DLL".into(),
                        "-Qunused-arguments".into(),
                    ]);
                }
            }
            f.cflags.extend(prebuilt.cflags.iter().cloned());
            f
        },
        targets,
        extra_libs: prebuilt.libs.clone(),
        extra_link: prebuilt.link.clone(),
        // GNU ld (Linux, MinGW) needs groups; macOS and lld-link don't.
        link_group: !cfg!(target_os = "macos") && (!windows || cfg.mingw),
        windows,
        mingw: windows && cfg.mingw,
    })
}

/// Whether a source file's name says it's for another OS (Go's rule):
/// `x_windows.c` / `x_win32.c`, `x_linux.c`, `x_macos.c` / `x_darwin.c`,
/// `x_posix.c` / `x_unix.c` (Linux and macOS). Only applied to files a
/// wildcard matched; a file named in `sources` is always built.
pub fn for_other_os(path: &Path, os: &str) -> bool {
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let Some((_, suffix)) = stem.rsplit_once(['_', '-']) else {
        return false;
    };
    let windows = os == "windows";
    match suffix {
        "windows" | "win32" | "win64" => !windows,
        "posix" | "unix" => windows,
        "linux" => os != "linux",
        "macos" | "darwin" | "osx" => os != "macos",
        _ => false,
    }
}

fn expand_sources(root: &Path, spec: &TargetSpec) -> Result<Vec<PathBuf>, PlanError> {
    let root_str = root
        .to_str()
        .ok_or_else(|| PlanError::NonUtf8Path(root.to_path_buf()))?;
    let escaped_root = glob::Pattern::escape(root_str);
    let bad = |pattern: &str, msg: String| PlanError::BadPattern {
        target: spec.name.clone(),
        pattern: pattern.to_string(),
        msg,
    };

    let mut found = BTreeSet::new();
    for pattern in &spec.sources {
        let full = format!("{escaped_root}/{pattern}");
        let entries = glob::glob(&full).map_err(|e| bad(pattern, e.to_string()))?;
        for entry in entries {
            let path = entry.map_err(|e| bad(pattern, e.to_string()))?;
            let wildcard = pattern.contains(['*', '?', '[']);
            if path.is_file() && !(wildcard && for_other_os(&path, std::env::consts::OS)) {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                found.insert(rel);
            }
        }
    }
    if found.is_empty() {
        return Err(PlanError::NoSources {
            target: spec.name.clone(),
            patterns: spec.sources.join(", "),
        });
    }
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Link, Profile};
    use std::fs;

    #[test]
    fn files_for_other_systems_are_left_out() {
        let p = Path::new;
        assert!(for_other_os(p("src/ffmpeg_windows.c"), "linux"));
        assert!(!for_other_os(p("src/ffmpeg_windows.c"), "windows"));
        assert!(for_other_os(p("src/hotreload_posix.c"), "windows"));
        assert!(!for_other_os(p("src/hotreload_posix.c"), "macos"));
        assert!(for_other_os(p("audio_linux.cpp"), "macos"));
        assert!(!for_other_os(p("audio_darwin.cpp"), "macos"));
        assert!(!for_other_os(p("my_window.cpp"), "linux"));
        assert!(
            !for_other_os(p("windows.cpp"), "linux"),
            "no suffix: always built"
        );
    }

    fn cfg(profile: Profile) -> BuildConfig {
        BuildConfig {
            profile,
            link: Link::Dynamic,
            lto: false,
            std: "c++20".into(),
            sanitize: false,
            extra_args: vec![],
            mingw: false,
        }
    }

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "").unwrap();
    }

    /// A program path, with `.exe` on Windows.
    fn exe(path: &str) -> PathBuf {
        PathBuf::from(format!("{path}{}", std::env::consts::EXE_SUFFIX))
    }

    fn bin(name: &str) -> TargetSpec {
        TargetSpec {
            name: name.into(),
            kind: TargetKind::Bin,
            root: PathBuf::new(),
            package: None,
            sources: vec!["src/**/*.cpp".into()],
            include: vec![],
        }
    }

    fn lib(name: &str, root: &Path, package: Option<&str>) -> TargetSpec {
        TargetSpec {
            name: name.into(),
            kind: TargetKind::Lib,
            root: root.to_path_buf(),
            package: package.map(Into::into),
            sources: vec!["lib/*.cpp".into()],
            include: vec!["lib/include".into()],
        }
    }

    fn plan_simple(root: &Path, specs: &[TargetSpec], profile: Profile) -> Result<Plan, PlanError> {
        plan(root, specs, &Prebuilt::default(), &cfg(profile), "c++")
    }

    #[test]
    fn globs_expand_sorted_and_relative() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        touch(dir.path(), "src/util/b.cpp");
        touch(dir.path(), "src/util/a.cpp");
        touch(dir.path(), "src/notes.txt");

        let p = plan_simple(dir.path(), &[bin("app")], Profile::Debug).unwrap();
        let t = &p.targets[0];
        assert_eq!(
            t.sources,
            vec![
                PathBuf::from("src/main.cpp"),
                PathBuf::from("src/util/a.cpp"),
                PathBuf::from("src/util/b.cpp"),
            ]
        );
        assert_eq!(t.output, exe("build/debug/app"));
    }

    #[test]
    fn release_uses_release_dir() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        let p = plan_simple(dir.path(), &[bin("app")], Profile::Release).unwrap();
        assert_eq!(p.targets[0].output, exe("build/release/app"));
    }

    #[test]
    fn project_path_with_glob_characters_works() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("weird [dir]");
        touch(&root, "src/main.cpp");
        let p = plan_simple(&root, &[bin("app")], Profile::Debug).unwrap();
        assert_eq!(p.targets[0].sources, vec![PathBuf::from("src/main.cpp")]);
    }

    #[test]
    fn no_matching_sources_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = plan_simple(dir.path(), &[bin("app")], Profile::Debug).unwrap_err();
        assert!(err.to_string().contains("no source files match"), "{err}");
    }

    #[test]
    fn lib_includes_are_visible_to_bins() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        touch(dir.path(), "lib/math.cpp");
        let specs = [lib("math", Path::new(""), None), bin("app")];
        let p = plan_simple(dir.path(), &specs, Profile::Debug).unwrap();
        assert_eq!(p.targets[0].output, PathBuf::from("build/debug/libmath.a"));
        assert_eq!(p.targets[1].include, vec![PathBuf::from("lib/include")]);
    }

    #[test]
    fn tests_get_their_own_directories() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        touch(dir.path(), "tests/app.cpp");
        let test = TargetSpec {
            name: "app".into(),
            kind: TargetKind::Test,
            sources: vec!["tests/app.cpp".into()],
            ..bin("app")
        };
        let p = plan_simple(dir.path(), &[bin("app"), test], Profile::Debug).unwrap();
        assert_eq!(p.targets[0].output, exe("build/debug/app"));
        assert_eq!(p.targets[1].output, exe("build/debug/tests/app"));
        assert_eq!(
            p.targets[1].obj_dir,
            PathBuf::from("build/debug/obj/tests/app")
        );
    }

    #[test]
    fn dependency_targets_build_from_their_own_root() {
        let project = tempfile::tempdir().unwrap();
        let dep = tempfile::tempdir().unwrap();
        touch(project.path(), "src/main.cpp");
        touch(dep.path(), "lib/text.cpp");
        let specs = [bin("app"), lib("text", dep.path(), Some("textlib"))];
        let prebuilt = Prebuilt {
            includes: vec!["/store/math/include".into()],
            libs: vec!["/store/math/lib/libmath.a".into()],
            cflags: vec!["-DMATH_STATIC".into()],
            link: vec![
                "/store/math/lib/libmath.a".into(),
                "-L/store/fmt/lib".into(),
                "-lfmt".into(),
            ],
        };
        let p = plan(
            project.path(),
            &specs,
            &prebuilt,
            &cfg(Profile::Debug),
            "c++",
        )
        .unwrap();

        let t = &p.targets[1];
        assert_eq!(t.sources, vec![PathBuf::from("lib/text.cpp")]);
        assert_eq!(t.input_for(&t.sources[0]), dep.path().join("lib/text.cpp"));
        assert_eq!(
            t.object_for(&t.sources[0]),
            PathBuf::from("build/debug/obj/deps/textlib/text/lib/text.cpp.o")
        );
        assert_eq!(
            t.output,
            PathBuf::from("build/debug/deps/textlib/libtext.a")
        );

        let dep_include = dep.path().join("lib/include");
        let expected = vec![dep_include, "/store/math/include".into()];
        assert_eq!(
            p.targets[0].include, expected,
            "bins see dependency headers"
        );
        assert_eq!(p.extra_libs, prebuilt.libs);
        assert_eq!(p.flags.cflags.last().unwrap(), "-DMATH_STATIC");
        assert_eq!(p.extra_link, prebuilt.link);
        // Only the debug -g: prebuilt libraries go in extra_link.
        assert_eq!(p.flags.ldflags, ["-g"]);
    }

    #[test]
    fn compile_invocations_match_targets() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        let p = plan(
            dir.path(),
            &[bin("app")],
            &Prebuilt::default(),
            &cfg(Profile::Debug),
            "g++",
        )
        .unwrap();
        let inv = p.compile_invocations();
        assert_eq!(inv.len(), 1);
        let obj = PathBuf::from("build/debug/obj/app/src/main.cpp.o");
        assert_eq!(inv[0].output, obj);
        let mut expected = vec!["g++", "-std=c++20", "-O0", "-g"];
        if cfg!(target_os = "macos") {
            expected.push("-D_LIBCPP_ENABLE_CXX20_REMOVED_TYPE_TRAITS");
        }
        if cfg!(windows) {
            expected.extend(["-fms-runtime-lib=dll", "-D_HAS_FEATURES_REMOVED_IN_CXX20=1"]);
        }
        expected.extend(WARNINGS);
        expected.extend([
            "-c",
            "src/main.cpp",
            "-o",
            "build/debug/obj/app/src/main.cpp.o",
        ]);
        assert_eq!(inv[0].arguments, expected);
    }
}
