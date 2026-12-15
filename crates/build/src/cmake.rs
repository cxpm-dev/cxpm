//! The CMake backend: builds CMake-based dependencies, and whole projects
//! that set `backend = "cmake"`.

use crate::config::{BuildConfig, Link, Profile};
use crate::plan::Prebuilt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A dependency: always a static library, installed into a prefix.
    Dependency,
    /// The user's own project.
    Project,
}

#[derive(Debug, thiserror::Error)]
pub enum CmakeError {
    #[error(
        "`cmake` was not found on PATH. Install it (e.g. `sudo pacman -S cmake`, \
         `sudo apt install cmake`, `brew install cmake`)"
    )]
    NotFound,
    #[error("cmake failed for {src}{log}")]
    Failed { src: String, log: String },
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
}

/// CMake code, after a project's `find_package` calls: loads the packages
/// whose targets the loaded ones link without loading them themselves
/// (freeglut's `OpenGL::GL`), which CMake would otherwise reject.
pub const LOAD_MISSING_PACKAGES: &str = "\
# Packages that loaded packages use without loading them (freeglut: OpenGL).
get_directory_property(cxpm_loaded IMPORTED_TARGETS)
foreach(cxpm_t IN LISTS cxpm_loaded)
  get_target_property(cxpm_uses ${cxpm_t} INTERFACE_LINK_LIBRARIES)
  foreach(cxpm_u IN LISTS cxpm_uses)
    # CMAKE_MATCH_* only after the match: ${} expands before if() runs.
    if(cxpm_u MATCHES \"([A-Za-z0-9_]+)::[A-Za-z0-9_.+-]+\")
      set(cxpm_pkg ${CMAKE_MATCH_1})
      if(NOT TARGET \"${CMAKE_MATCH_0}\")
        set(cxpm_found FALSE)
        foreach(cxpm_o IN LISTS cxpm_loaded)
          if(cxpm_o MATCHES \"^${cxpm_pkg}::\")
            set(cxpm_found TRUE)
          endif()
        endforeach()
        if(NOT cxpm_found)
          find_package(${cxpm_pkg} QUIET)
        endif()
      endif()
    endif()
  endforeach()
endforeach()
";

/// Translate a [`BuildConfig`] into CMake configure arguments. Pure.
///
/// `windows`: building with the MSVC libraries, where every object in a program
/// must use the same C runtime. Everything then uses the release DLL runtime
/// (`/MD`), as cxpm's native builds do, so a Debug project links with
/// `RelWithDebInfo` dependencies.
pub fn configure_args(
    cfg: &BuildConfig,
    role: Role,
    prefix_path: &[PathBuf],
    install_prefix: Option<&Path>,
    windows: bool,
) -> Vec<String> {
    // Dependencies are always optimized with debug info: faster, shared by
    // debug and release builds, and free of Debug-only library name suffixes
    // (`libspdlogd.a`) that their pkg-config files don't mention.
    let build_type = match (role, cfg.profile) {
        (Role::Dependency, _) => "RelWithDebInfo",
        (Role::Project, Profile::Debug) => "Debug",
        (Role::Project, Profile::Release) => "Release",
    };
    let std = cfg.std.trim_start_matches("c++");
    let mut args = vec![
        "-G".to_string(),
        "Ninja".to_string(),
        // cxpm passes settings for any library (ZLIB_USE_STATIC_LIBS, ...);
        // CMake would warn about each one a project doesn't use.
        "--no-warn-unused-cli".to_string(),
        format!("-DCMAKE_BUILD_TYPE={build_type}"),
        format!("-DCMAKE_CXX_STANDARD={std}"),
    ];
    if let Some(prefix) = install_prefix {
        args.push(format!("-DCMAKE_INSTALL_PREFIX={}", prefix.display()));
        args.push("-DCMAKE_INSTALL_LIBDIR=lib".into());
    }
    if !prefix_path.is_empty() {
        let joined: Vec<String> = prefix_path
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        args.push(format!("-DCMAKE_PREFIX_PATH={}", joined.join(";")));
    }
    if cfg.lto {
        args.push("-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON".into());
    }
    // cxpm's dependencies are static libraries. CMake's FindZLIB only knows
    // zlib's static file name on Windows (`zs.lib`) when asked for those.
    // Not on macOS: its own zlib (used when no zlib dependency is) is only a
    // shared library, which this would hide.
    if !cfg!(target_os = "macos") {
        args.push("-DZLIB_USE_STATIC_LIBS=ON".into());
    }
    // SFML's CMake package looks for its shared libraries unless told.
    args.push("-DSFML_STATIC_LIBRARIES=ON".into());
    if windows {
        args.push("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL".into());
        // Makes the variable work for projects that declare a minimum below 3.15.
        args.push("-DCMAKE_POLICY_DEFAULT_CMP0091=NEW".into());
    }
    // CMake 4 rejects `cmake_minimum_required` below 3.5, which many older
    // libraries and projects still declare; CMake's documented escape hatch.
    args.push("-DCMAKE_POLICY_VERSION_MINIMUM=3.5".into());
    match role {
        Role::Dependency => args.extend([
            "-DBUILD_SHARED_LIBS=OFF".into(),
            "-DCMAKE_POSITION_INDEPENDENT_CODE=ON".into(),
            "-DBUILD_TESTING=OFF".into(),
            // CMake 3.28+ scans every C++20 source for modules, which breaks
            // with some CMake and GCC versions (GCC 14 + CMake 3.28 on Windows:
            // "failed reading mapper ... .modmap") even in CMake's own compiler
            // check. Libraries that need modules turn it back on themselves.
            "-DCMAKE_CXX_SCAN_FOR_MODULES=OFF".into(),
        ]),
        Role::Project => {
            args.push("-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into());
            if cfg.link == Link::Static {
                args.push("-DCMAKE_EXE_LINKER_FLAGS=-static".into());
            }
            args.extend(cfg.extra_args.iter().cloned());
        }
    }
    args
}

/// Configure (only when the arguments changed), build, and optionally install.
/// With `quiet`, CMake's output is only shown (its last lines) if it fails;
/// otherwise it goes to stderr.
pub fn build(
    src: &Path,
    build_dir: &Path,
    args: &[String],
    install: bool,
    quiet: bool,
) -> Result<(), CmakeError> {
    build_with(Path::new("cmake"), src, build_dir, args, install, quiet)
}

/// [`build`] with a given `cmake` program (a downloaded CMake 3, see
/// [`needs_cmake3`]).
pub fn build_with(
    cmake: &Path,
    src: &Path,
    build_dir: &Path,
    args: &[String],
    install: bool,
    quiet: bool,
) -> Result<(), CmakeError> {
    let io_err = |context: String| move |source| CmakeError::Io { context, source };
    fs::create_dir_all(build_dir).map_err(io_err(format!("creating {}", build_dir.display())))?;

    let stamp = build_dir.join(".cxpm-configure-args");
    let wanted = format!("{}\n{}", cmake.display(), args.join("\n"));
    let configured = build_dir.join("CMakeCache.txt").exists()
        && fs::read_to_string(&stamp).is_ok_and(|old| old == wanted);
    if !configured {
        run(
            Command::new(cmake)
                .arg("-S")
                .arg(src)
                .arg("-B")
                .arg(build_dir)
                .args(args),
            src,
            quiet,
        )?;
        fs::write(&stamp, &wanted).map_err(io_err(format!("writing {}", stamp.display())))?;
    }
    run(
        Command::new(cmake).arg("--build").arg(build_dir),
        src,
        quiet,
    )?;
    if install {
        run(
            Command::new(cmake).arg("--install").arg(build_dir),
            src,
            quiet,
        )?;
    }
    Ok(())
}

fn run(cmd: &mut Command, src: &Path, quiet: bool) -> Result<(), CmakeError> {
    let spawn_err = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => CmakeError::NotFound,
        _ => CmakeError::Io {
            context: "running cmake".into(),
            source: e,
        },
    };
    let (ok, log) = if quiet && io::IsTerminal::is_terminal(&io::stderr()) {
        // A terminal: show the build's own step counter (ninja's `[12/345]`)
        // on one line, so long builds don't look stuck.
        use io::{BufRead, Write};
        use std::process::Stdio;
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(spawn_err)?;
        let stderr = child.stderr.take();
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut e) = stderr {
                let _ = io::Read::read_to_string(&mut e, &mut text);
            }
            text
        });
        let mut text = String::new();
        if let Some(out) = child.stdout.take() {
            for line in io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some((done, total)) = progress(&line) {
                    eprint!("\r    {done}/{total}   ");
                    let _ = io::stderr().flush();
                }
                text.push_str(&line);
                text.push('\n');
            }
        }
        let status = child.wait().map_err(spawn_err)?;
        text.push_str(&errors.join().unwrap_or_default());
        eprint!("\r{:24}\r", "");
        (status.success(), last_lines(&text, 40))
    } else if quiet {
        let out = cmd.output().map_err(spawn_err)?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), last_lines(&text, 40))
    } else {
        let status = cmd.stdout(io::stderr()).status().map_err(spawn_err)?;
        (status.success(), String::new())
    };
    if !ok {
        return Err(CmakeError::Failed {
            src: src.display().to_string(),
            log,
        });
    }
    Ok(())
}

/// Ninja's progress prefix: `[12/345] Building CXX ...` -> (12, 345).
fn progress(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix('[')?;
    let (counts, _) = rest.split_once(']')?;
    let (done, total) = counts.split_once('/')?;
    Some((done.trim().parse().ok()?, total.trim().parse().ok()?))
}

/// The last `n` lines, indented, with a leading newline (empty if no text).
fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let tail = &lines[lines.len().saturating_sub(n)..];
    tail.iter().map(|l| format!("\n    {l}")).collect()
}

/// Usage requirements of an installed package, from its pkg-config files.
///
/// `Ok(None)` if the package ships no `.pc` files (callers then fall back to
/// [`installed`]); `Err` if it does but `pkg-config` failed or is missing.
/// `search` is every dependency prefix, so `Requires:` lines resolve.
pub fn pkg_config(prefix: &Path, search: &[PathBuf]) -> Result<Option<Prebuilt>, String> {
    let names = pc_names(prefix);
    if names.is_empty() {
        return Ok(None);
    }
    let dirs = std::env::join_paths(
        search
            .iter()
            .flat_map(|p| [p.join("lib/pkgconfig"), p.join("share/pkgconfig")]),
    )
    .map_err(|e| format!("bad dependency path: {e}"))?;
    let output = Command::new("pkg-config")
        .args(["--cflags", "--libs", "--static"])
        .args(&names)
        .env("PKG_CONFIG_PATH", dirs)
        .output()
        .map_err(|e| format!("could not run pkg-config: {e}"))?;
    if !output.status.success() {
        return Err(failure_text(&names, &output.status, &output.stderr));
    }
    Ok(Some(parse_pkg_config(&String::from_utf8_lossy(
        &output.stdout,
    ))))
}

/// pkg-config's error, or the command and exit status when it printed none
/// (some Windows builds of pkg-config fail silently).
fn failure_text(names: &[String], status: &std::process::ExitStatus, stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr).trim().to_string();
    if text.is_empty() {
        format!("`pkg-config {}` failed with {status}", names.join(" "))
    } else {
        text
    }
}

fn pc_names(prefix: &Path) -> Vec<String> {
    let mut names: Vec<String> = ["lib/pkgconfig", "share/pkgconfig"]
        .iter()
        .flat_map(|d| fs::read_dir(prefix.join(d)).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "pc"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

/// Split `pkg-config --cflags --libs` output into includes, compile flags and
/// link flags (order kept).
pub fn parse_pkg_config(output: &str) -> Prebuilt {
    let mut p = Prebuilt::default();
    for token in output.split_whitespace() {
        if let Some(dir) = token.strip_prefix("-I") {
            let dir = PathBuf::from(dir);
            if !p.includes.contains(&dir) {
                p.includes.push(dir);
            }
        } else if token.starts_with("-D") || token.starts_with("-std=") || token == "-pthread" {
            if !p.cflags.iter().any(|f| f == token) {
                p.cflags.push(token.to_string());
            }
            if token == "-pthread" {
                p.link.push(token.to_string());
            }
        } else {
            p.link.push(token.to_string());
        }
    }
    p
}

/// Headers and static libraries an installed dependency provides.
pub fn installed(prefix: &Path) -> Prebuilt {
    let include = prefix.join("include");
    let mut libs: Vec<PathBuf> = fs::read_dir(prefix.join("lib"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // `libfoo.a` (Unix) or `foo.lib` (Windows).
        .filter(|p| p.extension().is_some_and(|e| e == "a" || e == "lib"))
        .collect();
    libs.sort();
    Prebuilt {
        includes: if include.is_dir() {
            vec![include]
        } else {
            vec![]
        },
        link: libs.iter().map(|l| l.display().to_string()).collect(),
        libs,
        ..Prebuilt::default()
    }
}

/// What linking `targets` of the installed CMake `package` requires, as CMake
/// itself computes it from the package's config files: include dirs, defines,
/// compile options and the link line. More reliable than pkg-config files
/// (Windows-specific defines, library names, `include/eigen3`-style dirs).
///
/// Configures a two-target project in `dir`: `base` links nothing, `probe`
/// links the targets; the difference between their settings in the generated
/// `build.ninja` is the package's usage. `package` is what goes in
/// The CMake script that links every library cxpm provided into every
/// program of a project (appended to CMake's standard libraries, the end of
/// each link line): old Find modules (FindSDL2_ttf, FindASSIMP) name only a
/// library's own file, but a static library also needs what it uses
/// (FreeType, zlib, ws2_32). `group`: wrap in a GNU ld link group.
pub fn link_all_script(link: &[String], group: bool) -> String {
    let quoted: Vec<String> = link
        .iter()
        .map(|a| {
            let a = a.replace('\\', "/");
            if a.contains(' ') {
                format!("\\\"{a}\\\"")
            } else {
                a
            }
        })
        .collect();
    let mut line = quoted.join(" ");
    if group && link.len() > 1 {
        line = format!("-Wl,--start-group {line} -Wl,--end-group");
    }
    format!(
        "# Written by cxpm: every library cxpm provided is linked into every program,\n\
         # also where a Find module names only a library's own file.\n\
         foreach(cxpm_lang C CXX)\n  \
         string(APPEND CMAKE_${{cxpm_lang}}_STANDARD_LIBRARIES \" {line}\")\n\
         endforeach()\n"
    )
}

/// Write [`link_all_script`] into `dir`; the configure argument that loads it
/// after the project's first `project()`. None without libraries.
pub fn link_all_arg(dir: &Path, link: &[String], group: bool) -> io::Result<Option<String>> {
    if link.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let file = dir.join("cxpm-link-all.cmake");
    let text = link_all_script(link, group);
    if fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        fs::write(&file, &text)?;
    }
    Ok(Some(format!(
        "-DCMAKE_PROJECT_TOP_LEVEL_INCLUDES={}",
        file.display().to_string().replace('\\', "/")
    )))
}

/// Whether a project's CMake files ask for behavior CMake 4 removed:
/// `cmake_policy(SET CMP00xx OLD)` for a policy older than CMake 3.5 (up to
/// CMP0065), as GLFW 3.0 does. CMake 4 refuses those; CMake 3 builds them.
pub fn needs_cmake3(src: &Path) -> bool {
    fn scan(dir: &Path, depth: usize) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        entries.flatten().map(|e| e.path()).any(|p| {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if p.is_dir() {
                depth < 6
                    && !name.starts_with('.')
                    && !["build", "out", "target"].contains(&name.as_str())
                    && scan(&p, depth + 1)
            } else if name == "CMakeLists.txt" || name.ends_with(".cmake") {
                fs::read_to_string(&p).is_ok_and(|t| removed_policy(&t))
            } else {
                false
            }
        })
    }
    scan(src, 0)
}

/// `cmake_policy(SET CMP0000..CMP0065 OLD)` in a CMake file's text.
fn removed_policy(text: &str) -> bool {
    // Without comments (SDL2 has `#cmake_policy(SET CMP0042 OLD)`).
    let code: String = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let upper = code.to_ascii_uppercase();
    let mut at = 0;
    while let Some(i) = upper[at..].find("CMAKE_POLICY") {
        let rest = &upper[at + i + "CMAKE_POLICY".len()..];
        at += i + 1;
        let Some(args) = rest.trim_start().strip_prefix('(') else {
            continue;
        };
        let words: Vec<&str> = args
            .split(')')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        if let ["SET", policy, "OLD"] = words.as_slice()
            && let Some(n) = policy
                .strip_prefix("CMP")
                .and_then(|n| n.parse::<u32>().ok())
            && n <= 65
        {
            return true;
        }
    }
    false
}

/// The installed CMake's major version.
pub fn major_version(cmake: &Path) -> Option<u32> {
    let out = Command::new(cmake).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let version = text.split_whitespace().nth(2)?;
    version.split('.').next()?.parse().ok()
}

/// `find_package` (`REQUIRED` is added after the name). `args` are the
/// configure arguments (generator, prefix path, compiler settings).
///
/// Without `targets`, links every library target the package defines (its
/// imported targets of a library type) and returns their names too.
pub fn probe_usage(
    dir: &Path,
    args: &[String],
    package: &str,
    targets: &[String],
) -> Result<(Prebuilt, Vec<String>), CmakeError> {
    let io_err = |context: String| move |source| CmakeError::Io { context, source };
    let src = dir.join("src");
    fs::create_dir_all(&src).map_err(io_err(format!("creating {}", src.display())))?;
    let find = find_package_args(package);
    let link = if targets.is_empty() {
        // IMPORTED_TARGETS: what find_package created in this directory (CMake 3.21).
        "get_directory_property(cxpm_imported IMPORTED_TARGETS)\n\
         set(cxpm_libs)\n\
         foreach(t IN LISTS cxpm_imported)\n\
           get_target_property(cxpm_type ${t} TYPE)\n\
           if(cxpm_type MATCHES \"LIBRARY\" AND NOT t IN_LIST cxpm_before)\n\
             list(APPEND cxpm_libs ${t})\n\
           endif()\n\
         endforeach()\n\
         list(JOIN cxpm_libs \" \" cxpm_text)\n\
         file(WRITE \"${CMAKE_BINARY_DIR}/targets.txt\" \"${cxpm_text}\")\n\
         target_link_libraries(probe PRIVATE ${cxpm_libs})\n"
            .to_string()
    } else {
        format!(
            "file(WRITE \"${{CMAKE_BINARY_DIR}}/targets.txt\" \"{0}\")\n\
             target_link_libraries(probe PRIVATE {0})\n",
            targets.join(" ")
        )
    };
    let lists = format!(
        "cmake_minimum_required(VERSION 3.16)\n\
         project(cxpm_probe CXX)\n\
         # Some packages use Threads::Threads without loading it (angelscript).\n\
         find_package(Threads)\n\
         get_directory_property(cxpm_before IMPORTED_TARGETS)\n\
         find_package({find})\n\
         add_executable(base main.cpp)\n\
         add_executable(probe main.cpp)\n\
         {link}{LOAD_MISSING_PACKAGES}"
    );
    for (name, text) in [
        ("CMakeLists.txt", lists.as_str()),
        ("main.cpp", "int main() {}\n"),
    ] {
        let path = src.join(name);
        fs::write(&path, text).map_err(io_err(format!("writing {}", path.display())))?;
    }
    let build = dir.join("build");
    let _ = fs::remove_dir_all(&build);
    run(
        Command::new("cmake")
            .arg("-S")
            .arg(&src)
            .arg("-B")
            .arg(&build)
            .args(args),
        &src,
        true,
    )?;
    let ninja = build.join("build.ninja");
    let text =
        fs::read_to_string(&ninja).map_err(io_err(format!("reading {}", ninja.display())))?;
    let usage = parse_probe(&text, cfg!(windows)).ok_or_else(|| CmakeError::Failed {
        src: src.display().to_string(),
        log: "\n  couldn't read the probe's build.ninja".into(),
    })?;
    let linked = fs::read_to_string(build.join("targets.txt")).unwrap_or_default();
    let linked: Vec<String> = linked.split_whitespace().map(str::to_string).collect();
    if linked.is_empty() {
        return Err(CmakeError::Failed {
            src: src.display().to_string(),
            log: format!("\n  find_package({package}) defined no library targets"),
        });
    }
    Ok((usage, linked))
}

/// `ZLIB CONFIG COMPONENTS static` -> `ZLIB REQUIRED CONFIG COMPONENTS static`:
/// `REQUIRED` must come before a component list.
pub fn find_package_args(find: &str) -> String {
    match find.split_once(' ') {
        Some((name, rest)) => format!("{name} REQUIRED {rest}"),
        None => format!("{find} REQUIRED"),
    }
}

/// A build statement's variables: (name, value).
type Vars = Vec<(String, String)>;

/// The usage of `probe` over `base` in a CMake-generated `build.ninja`.
pub fn parse_probe(ninja: &str, windows: bool) -> Option<Prebuilt> {
    // Variables of the build statement whose rule contains `rule_part`.
    let vars = |rule_part: &str| -> Option<Vars> {
        let mut lines = ninja.lines();
        lines.find(|l| {
            l.starts_with("build ")
                && l.split_once(": ").is_some_and(|(_, rest)| {
                    rest.split(' ')
                        .next()
                        .is_some_and(|r| r.contains(rule_part))
                })
        })?;
        Some(
            lines
                .take_while(|l| l.starts_with("  "))
                .filter_map(|l| l.trim().split_once(" = "))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    };
    let get = |vars: &[(String, String)], key: &str| -> Vec<String> {
        vars.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| split_args(&unescape_ninja(v), windows))
            .unwrap_or_default()
    };
    let compile = (vars("CXX_COMPILER__probe_")?, vars("CXX_COMPILER__base_")?);
    let link = (
        vars("CXX_EXECUTABLE_LINKER__probe_")?,
        vars("CXX_EXECUTABLE_LINKER__base_")?,
    );
    // Tokens of `probe` that `base` doesn't have, in order. Paths into the
    // probe's own build folder (CMake 4's `-Wl,--dependency-file=...`) aren't
    // the package's.
    let added = |pair: &(Vars, Vars), key: &str| -> Vec<String> {
        let base = get(&pair.1, key);
        get(&pair.0, key)
            .into_iter()
            .filter(|t| !base.contains(t) && !t.contains("probe.dir"))
            .collect()
    };

    let mut usage = Prebuilt::default();
    let mut includes = added(&compile, "INCLUDES").into_iter();
    while let Some(t) = includes.next() {
        let path = match t.as_str() {
            "-I" | "-isystem" | "-iquote" | "-idirafter" => includes.next(),
            _ => ["-isystem", "-I"]
                .iter()
                .find_map(|p| t.strip_prefix(p))
                .map(str::to_string),
        };
        if let Some(path) = path.filter(|p| !p.is_empty()) {
            usage.includes.push(PathBuf::from(path));
        }
    }
    usage.cflags.extend(added(&compile, "DEFINES"));
    // The standard is the project's choice, not the package's.
    usage.cflags.extend(
        added(&compile, "FLAGS")
            .into_iter()
            .filter(|f| !f.starts_with("-std=")),
    );
    // The link libraries are taken whole, not as a difference: on Windows
    // CMake links its standard system libraries (user32, gdi32, ...) into every
    // program, `base` too, and packages like GLFW rely on that.
    let libraries: Vec<String> = get(&link.0, "LINK_LIBRARIES")
        .into_iter()
        .filter(|t| !t.contains("probe.dir"))
        .collect();
    let link_items = added(&link, "LINK_FLAGS")
        .into_iter()
        .chain(added(&link, "LINK_PATH"))
        .chain(libraries);
    for item in link_items {
        let path = Path::new(&item);
        if !item.starts_with('-') && path.is_absolute() && !usage.libs.iter().any(|l| l == path) {
            usage.libs.push(path.to_path_buf());
        }
        usage.link.push(item);
    }
    Some(usage)
}

/// Undo ninja's `$` escapes in a variable value.
fn unescape_ninja(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '$' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Split a command-line fragment as CMake quoted it: double quotes everywhere,
/// and on Unix also single quotes and backslash escapes.
fn split_args(text: &str, windows: bool) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '"' => {
                in_arg = true;
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' if !windows && matches!(chars.peek(), Some('"' | '\\')) => {
                            current.push(chars.next().unwrap());
                        }
                        q => current.push(q),
                    }
                }
            }
            '\'' if !windows => {
                in_arg = true;
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    current.push(q);
                }
            }
            '\\' if !windows => {
                in_arg = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    args
}

/// A short hash identifying one build of a dependency. Anything that changes
/// the produced binaries must be one of the `parts`.
pub fn build_key(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_usage_is_what_the_package_adds() {
        // Trimmed from a real CMake 4 build.ninja (yaml-cpp + Threads).
        let ninja = r#"
build CMakeFiles/base.dir/main.cpp.o: CXX_COMPILER__base_unscanned_RelWithDebInfo /p/src/main.cpp
  FLAGS = -O2 -g -DNDEBUG -std=gnu++20
  OBJECT_DIR = CMakeFiles/base.dir

build CMakeFiles/probe.dir/main.cpp.o: CXX_COMPILER__probe_unscanned_RelWithDebInfo /p/src/main.cpp
  DEFINES = -DYAML_CPP_STATIC_DEFINE
  FLAGS = -O2 -g -DNDEBUG -std=gnu++20 -pthread
  INCLUDES = -isystem "/store/my libs/include" -I/store/other
  OBJECT_DIR = CMakeFiles/probe.dir

build base: CXX_EXECUTABLE_LINKER__base_RelWithDebInfo CMakeFiles/base.dir/main.cpp.o
  FLAGS = -O2 -g -DNDEBUG
  LINK_LIBRARIES = -lm

build probe: CXX_EXECUTABLE_LINKER__probe_RelWithDebInfo CMakeFiles/probe.dir/main.cpp.o | /store/lib/libyaml-cpp.a
  FLAGS = -O2 -g -DNDEBUG
  LINK_FLAGS = -Wl,--dependency-file=CMakeFiles/probe.dir/link.d
  LINK_LIBRARIES = /store/lib/libyaml-cpp.a  -pthread  -lm
"#;
        let usage = parse_probe(ninja, false).unwrap();
        assert_eq!(
            usage.includes,
            [
                PathBuf::from("/store/my libs/include"),
                PathBuf::from("/store/other")
            ]
        );
        assert_eq!(usage.cflags, ["-DYAML_CPP_STATIC_DEFINE", "-pthread"]);
        assert_eq!(usage.link, ["/store/lib/libyaml-cpp.a", "-pthread", "-lm"]);
        // Files to relink against: absolute paths (on Windows that needs a drive).
        if cfg!(unix) {
            assert_eq!(usage.libs, [PathBuf::from("/store/lib/libyaml-cpp.a")]);
        }
        assert!(parse_probe("garbage", false).is_none());
    }

    #[test]
    fn reads_ninja_progress() {
        assert_eq!(
            progress("[12/345] Building CXX object a.o"),
            Some((12, 345))
        );
        assert_eq!(progress("[1/2] Linking"), Some((1, 2)));
        assert_eq!(progress("-- Configuring done"), None);
        assert_eq!(progress("[x/y] nope"), None);
    }

    #[test]
    fn required_goes_before_components() {
        assert_eq!(find_package_args("fmt"), "fmt REQUIRED");
        assert_eq!(
            find_package_args("ZLIB CONFIG COMPONENTS static"),
            "ZLIB REQUIRED CONFIG COMPONENTS static"
        );
    }

    #[test]
    fn splits_cmake_quoting() {
        assert_eq!(
            split_args(r#"-I"C:/my libs/inc" -DX=1"#, true),
            ["-IC:/my libs/inc", "-DX=1"]
        );
        assert_eq!(
            split_args(r#"-I/a\ b '-DY=2 3' "q\"x""#, false),
            ["-I/a b", "-DY=2 3", "q\"x"]
        );
    }

    fn cfg() -> BuildConfig {
        BuildConfig {
            profile: Profile::Debug,
            link: Link::Dynamic,
            lto: false,
            std: "c++20".into(),
            sanitize: false,
            extra_args: vec!["-DFOO=1".into()],
            mingw: false,
        }
    }

    /// The same on every OS (snapshots): drops the one macOS difference,
    /// checked in `zlib_is_static_except_on_macos`.
    fn portable(mut args: Vec<String>) -> Vec<String> {
        args.retain(|a| a != "-DZLIB_USE_STATIC_LIBS=ON");
        args
    }

    #[test]
    fn zlib_is_static_except_on_macos() {
        let args = configure_args(&cfg(), Role::Dependency, &[], None, false);
        let zlib = args.contains(&"-DZLIB_USE_STATIC_LIBS=ON".to_string());
        assert_eq!(zlib, !cfg!(target_os = "macos"));
    }

    #[test]
    fn every_library_on_every_link_line() {
        let link = vec![
            "/store/ttf/lib/libSDL2_ttf.a".to_string(),
            "/store/my libs/libfreetype.a".to_string(),
            "-lws2_32".to_string(),
        ];
        let script = link_all_script(&link, true);
        assert!(
            script.contains(
                "string(APPEND CMAKE_${cxpm_lang}_STANDARD_LIBRARIES \" -Wl,--start-group \
                 /store/ttf/lib/libSDL2_ttf.a \\\"/store/my libs/libfreetype.a\\\" -lws2_32 \
                 -Wl,--end-group\")"
            ),
            "{script}"
        );
        assert!(!link_all_script(&link, false).contains("--start-group"));
    }

    #[test]
    fn policies_cmake_4_removed() {
        assert!(removed_policy("cmake_policy(SET CMP0042 OLD)"));
        assert!(removed_policy(
            "if(X)\n    CMAKE_POLICY( SET CMP0026 OLD )\nendif()"
        ));
        assert!(!removed_policy("cmake_policy(SET CMP0042 NEW)"));
        assert!(
            !removed_policy("cmake_policy(SET CMP0091 OLD)"),
            "newer: still allowed"
        );
        assert!(!removed_policy("cmake_policy(PUSH)\ncmake_policy(POP)"));
        assert!(
            !removed_policy("#cmake_policy(SET CMP0042 OLD)"),
            "a comment"
        );
        assert!(!removed_policy(
            "message(x) # cmake_policy(SET CMP0042 OLD)"
        ));
    }

    #[test]
    fn dependency_args() {
        let c = BuildConfig {
            profile: Profile::Release,
            lto: true,
            ..cfg()
        };
        let args = configure_args(
            &c,
            Role::Dependency,
            &["/store/a".into(), "/store/b".into()],
            Some(Path::new("/store/prefix")),
            false,
        );
        insta::assert_debug_snapshot!(portable(args));
    }

    #[test]
    fn project_args() {
        let c = BuildConfig {
            link: Link::Static,
            ..cfg()
        };
        insta::assert_debug_snapshot!(portable(configure_args(
            &c,
            Role::Project,
            &[],
            None,
            false
        )));
    }

    #[test]
    fn dependencies_ignore_passthrough_args() {
        let args = configure_args(&cfg(), Role::Dependency, &[], None, false);
        assert!(!args.contains(&"-DFOO=1".to_string()));
    }

    #[test]
    fn dependencies_are_not_scanned_for_modules() {
        let off = "-DCMAKE_CXX_SCAN_FOR_MODULES=OFF".to_string();
        assert!(configure_args(&cfg(), Role::Dependency, &[], None, false).contains(&off));
        // The project's own CMakeLists.txt decides for itself.
        assert!(!configure_args(&cfg(), Role::Project, &[], None, false).contains(&off));
    }

    #[test]
    fn silent_pkg_config_failure_still_explains() {
        let status = Command::new("cargo")
            .arg("--no-such-flag")
            .output()
            .unwrap()
            .status;
        let names = ["catch2".to_string(), "catch2-with-main".to_string()];
        let text = failure_text(&names, &status, b"  \n");
        assert!(
            text.starts_with("`pkg-config catch2 catch2-with-main` failed with"),
            "{text}"
        );
        assert_eq!(
            failure_text(&names, &status, b"no such package\n"),
            "no such package"
        );
    }

    #[test]
    fn windows_uses_the_release_dll_runtime_everywhere() {
        let runtime = "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL".to_string();
        for role in [Role::Project, Role::Dependency] {
            assert!(configure_args(&cfg(), role, &[], None, true).contains(&runtime));
            assert!(!configure_args(&cfg(), role, &[], None, false).contains(&runtime));
        }
    }

    #[test]
    fn build_key_changes_with_any_part() {
        let a = build_key(&["fmt", "abc", "debug"]);
        assert_eq!(a.len(), 16);
        assert_eq!(a, build_key(&["fmt", "abc", "debug"]));
        assert_ne!(a, build_key(&["fmt", "abc", "release"]));
        assert_ne!(build_key(&["ab", "c"]), build_key(&["a", "bc"]));
    }

    #[test]
    fn pkg_config_output_is_split() {
        let p = parse_pkg_config(
            "-DSPDLOG_COMPILED_LIB -DSPDLOG_FMT_EXTERNAL -I/s/spdlog/include -I/s/fmt/include \
             -pthread -L/s/spdlog/lib -lspdlog -L/s/fmt/lib -lfmt -I/s/fmt/include\n",
        );
        assert_eq!(
            p.includes,
            [
                PathBuf::from("/s/spdlog/include"),
                PathBuf::from("/s/fmt/include")
            ]
        );
        assert_eq!(
            p.cflags,
            ["-DSPDLOG_COMPILED_LIB", "-DSPDLOG_FMT_EXTERNAL", "-pthread"]
        );
        assert_eq!(
            p.link,
            [
                "-pthread",
                "-L/s/spdlog/lib",
                "-lspdlog",
                "-L/s/fmt/lib",
                "-lfmt"
            ]
        );
    }

    #[test]
    fn pkg_config_reads_installed_pc_files() {
        if Command::new("pkg-config")
            .arg("--version")
            .output()
            .is_err()
        {
            assert!(
                std::env::var_os("CI").is_none(),
                "pkg-config is required in CI"
            );
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let (base, top) = (tmp.path().join("base"), tmp.path().join("top"));
        for (prefix, name, extra) in [(&base, "base", ""), (&top, "top", "Requires: base\n")] {
            fs::create_dir_all(prefix.join("lib/pkgconfig")).unwrap();
            let pc = format!(
                "prefix={}\nName: {name}\nDescription: t\nVersion: 1\n{extra}\
                 Cflags: -I${{prefix}}/include -DUSE_{name}\nLibs: -L${{prefix}}/lib -l{name}\n",
                prefix.display()
            );
            fs::write(prefix.join(format!("lib/pkgconfig/{name}.pc")), pc).unwrap();
        }
        let p = pkg_config(&top, &[top.clone(), base.clone()])
            .unwrap()
            .unwrap();
        assert!(p.cflags.contains(&"-DUSE_top".to_string()), "{p:?}");
        assert!(
            p.cflags.contains(&"-DUSE_base".to_string()),
            "Requires: resolved: {p:?}"
        );
        assert!(p.link.contains(&"-lbase".to_string()), "{p:?}");
        assert_eq!(pkg_config(tmp.path(), &[]), Ok(None), "no .pc files");
        assert!(
            pkg_config(&top, std::slice::from_ref(&top)).is_err(),
            "missing Requires: is an error"
        );
    }

    #[test]
    fn quiet_failures_include_cmake_output() {
        if Command::new("cmake").arg("--version").output().is_err() {
            assert!(std::env::var_os("CI").is_none(), "cmake is required in CI");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("CMakeLists.txt"),
            "cmake_minimum_required(VERSION 3.16)\nproject(x NONE)\nmessage(FATAL_ERROR \"boom from test\")\n",
        )
        .unwrap();
        let err = build(tmp.path(), &tmp.path().join("b"), &[], false, true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("boom from test"), "{err}");
    }

    #[test]
    fn load_missing_packages_ignores_stale_matches() {
        if Command::new("cmake").arg("--version").output().is_err() {
            assert!(std::env::var_os("CI").is_none(), "cmake is required in CI");
            return;
        }
        // A Find module's regex (FindLibLZMA) leaves a list in CMAKE_MATCH_0;
        // the snippet must still load the package `Lib::lib` uses.
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("DepConfig.cmake"),
            "add_library(Dep::dep INTERFACE IMPORTED)\nmessage(STATUS \"dep loaded\")\n",
        )
        .unwrap();
        fs::write(
            tmp.path().join("CMakeLists.txt"),
            format!(
                "cmake_minimum_required(VERSION 3.21)\nproject(x NONE)\n\
                 add_library(Lib::lib INTERFACE IMPORTED)\n\
                 set_target_properties(Lib::lib PROPERTIES INTERFACE_LINK_LIBRARIES Dep::dep)\n\
                 if(\"#define A 1;#define B 2\" MATCHES \".*\")\nendif()\n\
                 {LOAD_MISSING_PACKAGES}"
            ),
        )
        .unwrap();
        let out = Command::new("cmake")
            .args(["-G", "Ninja", "-S"])
            .arg(tmp.path())
            .arg("-B")
            .arg(tmp.path().join("b"))
            .arg(format!("-DDep_DIR={}", tmp.path().display()))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{text}");
        assert!(text.contains("dep loaded"), "{text}");
    }

    #[test]
    fn last_lines_keeps_the_tail() {
        assert_eq!(last_lines("a\nb\nc", 2), "\n    b\n    c");
        assert_eq!(last_lines("", 5), "");
    }

    #[test]
    fn installed_finds_headers_and_static_libs() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        fs::create_dir_all(prefix.join("include")).unwrap();
        fs::create_dir_all(prefix.join("lib/cmake")).unwrap();
        fs::write(prefix.join("lib/libb.a"), "").unwrap();
        fs::write(prefix.join("lib/liba.a"), "").unwrap();
        let p = installed(prefix);
        assert_eq!(p.includes, vec![prefix.join("include")]);
        assert_eq!(
            p.libs,
            vec![prefix.join("lib/liba.a"), prefix.join("lib/libb.a")]
        );
        assert_eq!(p.link.len(), 2, "every library is also a link argument");
    }
}
