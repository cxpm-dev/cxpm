//! `cxpm doctor`: check that everything cxpm needs is installed, and say how
//! to install what's missing on this system.

use anyhow::{Result, bail};
use cxpm_fetch::{Store, tools};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// cxpm can't build anything without it.
    Required,
    /// Most libraries need it.
    Recommended,
    /// Only for one feature.
    Optional,
}

/// A tool cxpm runs, and the package that provides it per package manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Compiler,
    /// LLVM is installed but older than Visual Studio needs (Windows).
    NewerLlvm,
    Cmake,
    Git,
    Curl,
    Tar,
    PkgConfig,
    ClangFormat,
    Sanitizers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Apt,
    Pacman,
    Dnf,
    Brew,
    Winget,
}

impl Manager {
    /// The package manager for this system. `os_release` is the text of
    /// `/etc/os-release` on Linux.
    pub fn detect(os: &str, os_release: Option<&str>) -> Option<Manager> {
        match os {
            "macos" => Some(Manager::Brew),
            "windows" => Some(Manager::Winget),
            "linux" => {
                let text = os_release?;
                let ids: Vec<&str> = text
                    .lines()
                    .filter_map(|l| l.strip_prefix("ID=").or(l.strip_prefix("ID_LIKE=")))
                    .flat_map(|v| v.trim_matches('"').split_whitespace())
                    .collect();
                let any = |names: &[&str]| ids.iter().any(|i| names.contains(i));
                if any(&["debian", "ubuntu"]) {
                    Some(Manager::Apt)
                } else if any(&["arch"]) {
                    Some(Manager::Pacman)
                } else if any(&["fedora", "rhel", "centos"]) {
                    Some(Manager::Dnf)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn package(self, tool: Tool) -> Option<&'static str> {
        use Manager::*;
        use Tool::*;
        Some(match (self, tool) {
            (Apt, Compiler) => "build-essential",
            (Pacman, Compiler) => "base-devel",
            (Dnf, Compiler) => "gcc-c++",
            (Brew, Compiler) => return None, // xcode-select, see install_command
            (Winget, Compiler) => "LLVM.LLVM",
            (_, NewerLlvm) => return None, // see install_command
            (Apt | Pacman | Brew | Dnf, Cmake) => "cmake",
            (Winget, Cmake) => "Kitware.CMake",
            (Winget, Git) => "Git.Git",
            (_, Git) => "git",
            (Winget, Curl | Tar) => return None, // part of Windows 10+
            (_, Curl) => "curl",
            (_, Tar) => "tar",
            (Apt, PkgConfig) => "pkg-config",
            (Pacman | Brew | Dnf, PkgConfig) => "pkgconf",
            (Winget, PkgConfig) => return None, // optional on Windows
            (Apt | Brew, ClangFormat) => "clang-format",
            (Pacman, ClangFormat) => "clang",
            (Dnf, ClangFormat) => "clang-tools-extra",
            (Winget, ClangFormat) => "LLVM.LLVM",
            (Apt | Pacman, Sanitizers) => return None, // come with the compiler
            (Dnf, Sanitizers) => "libasan libubsan",
            (Brew | Winget, Sanitizers) => return None,
        })
    }
}

/// What the install commands depend on besides the package manager.
#[derive(Debug, Clone, Copy, Default)]
pub struct Setup {
    /// The compiler is MinGW's gcc (Windows).
    pub mingw: bool,
    /// ...from this MSYS2 environment.
    pub msys2: Option<crate::wintools::Msys2>,
}

/// One command that installs every tool in `missing`.
pub fn install_command(manager: Manager, missing: &[Tool], setup: Setup) -> Vec<String> {
    let mut commands = Vec::new();
    let mut missing = missing.to_vec();
    // MinGW from MSYS2: clang-format comes from the same place as gcc, not
    // from LLVM (whose clang would compete with gcc).
    if let (Manager::Winget, Some(msys2)) = (manager, setup.msys2)
        && missing.contains(&Tool::ClangFormat)
    {
        missing.retain(|t| *t != Tool::ClangFormat);
        commands.push(format!(
            "In the \"{}\" terminal: pacman -S {}-clang-tools-extra",
            msys2.terminal, msys2.prefix
        ));
    }
    let mut packages: Vec<&str> = Vec::new();
    for p in missing.iter().filter_map(|t| manager.package(*t)) {
        if !packages.contains(&p) {
            packages.push(p);
        }
    }
    if manager == Manager::Brew && missing.contains(&Tool::Compiler) {
        commands.push("xcode-select --install".to_string());
    }
    if manager == Manager::Winget && missing.contains(&Tool::Compiler) {
        commands.push(
            "Install Visual Studio Build Tools with \"Desktop development with C++\" \
             (https://visualstudio.microsoft.com/downloads/)"
                .to_string(),
        );
    }
    if missing.contains(&Tool::NewerLlvm) {
        commands.push(match manager {
            Manager::Winget => "winget upgrade LLVM.LLVM".to_string(),
            _ => "Install a newer LLVM (https://github.com/llvm/llvm-project/releases)".to_string(),
        });
    }
    if !packages.is_empty() {
        let list = packages.join(" ");
        commands.push(match manager {
            Manager::Apt => format!("sudo apt install {list}"),
            Manager::Pacman => format!("sudo pacman -S --needed {list}"),
            Manager::Dnf => format!("sudo dnf install {list}"),
            Manager::Brew => format!("brew install {list}"),
            Manager::Winget => format!("winget install {list}"),
        });
    }
    if manager == Manager::Winget && setup.mingw && missing.contains(&Tool::ClangFormat) {
        commands.push(
            "(LLVM only provides clang-format here: cxpm finds it without adding LLVM to PATH, \
             and keeps using MinGW)"
                .to_string(),
        );
    }
    // The other Windows route, after the whole first one (MinGW is what many
    // courses teach).
    if manager == Manager::Winget && missing.contains(&Tool::Compiler) {
        commands.push(
            "Or use MinGW instead: winget install MSYS2.MSYS2, then in the \"MSYS2 UCRT64\" \
             terminal: pacman -S mingw-w64-ucrt-x86_64-gcc, and add C:\\msys64\\ucrt64\\bin to PATH"
                .to_string(),
        );
    }
    commands
}

/// The command for what cxpm needs, and apart the one for the optional tools
/// (minus those the first one already installs: LLVM is compiler and
/// clang-format on Windows).
fn install_commands(
    manager: Manager,
    needed: &[Tool],
    optional: &[Tool],
    setup: Setup,
) -> (Vec<String>, Vec<String>) {
    let optional: Vec<Tool> = optional
        .iter()
        .copied()
        .filter(|o| {
            manager.package(*o).is_none()
                || !needed
                    .iter()
                    .any(|n| manager.package(*n) == manager.package(*o))
        })
        .collect();
    (
        install_command(manager, needed, setup),
        install_command(manager, &optional, setup),
    )
}

struct Check {
    tool: Option<Tool>,
    name: &'static str,
    need: Need,
    /// Ok: what was found. Err: what's wrong.
    result: Result<String, String>,
}

/// First line of `program --version`, or why it couldn't run.
fn version(program: &str) -> Result<String, String> {
    version_at(tools::find_on_path(
        program,
        &env::var_os("PATH").unwrap_or_default(),
    ))
}

fn version_at(path: Option<std::path::PathBuf>) -> Result<String, String> {
    let Some(path) = path else {
        return Err("not found".into());
    };
    match Command::new(&path).arg("--version").output() {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            let line: String = text
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .take(60)
                .collect();
            Ok(if line.is_empty() {
                path.display().to_string()
            } else {
                line
            })
        }
        Err(e) => Err(format!(
            "found at {}, but it doesn't run: {e}",
            path.display()
        )),
    }
}

/// Compile and run a tiny program with `cxx` (and `flags`), the way builds do.
fn compiles(cxx: &str, flags: &[&str]) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let src = dir.path().join("check.cpp");
    let exe = dir
        .path()
        .join(if cfg!(windows) { "check.exe" } else { "check" });
    fs::write(
        &src,
        "#include <iostream>\n#include <vector>\nint main() { std::vector<int> v{1, 2}; \
         std::cout << v.size() << '\\n'; }\n",
    )
    .map_err(|e| e.to_string())?;
    let mut cmd = Command::new(cxx);
    cmd.args(["-std=c++20"])
        .args(flags)
        .arg(&src)
        .arg("-o")
        .arg(&exe);
    if cfg!(windows) && !crate::project::targets_mingw(cxx) {
        cmd.arg("-fms-runtime-lib=dll");
    }
    let out = cmd
        .output()
        .map_err(|e| format!("`{cxx}` doesn't run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "can't compile a test program: {}",
            compile_error(&String::from_utf8_lossy(&out.stderr))
        ));
    }
    if cfg!(windows) && flags.iter().any(|f| f.starts_with("-fsanitize=")) {
        // As cxpm's builds do: the runtime DLL goes next to the program.
        crate::build::copy_sanitizer_runtime(cxx, dir.path()).map_err(|e| e.to_string())?;
    }
    match Command::new(&exe).output() {
        Ok(o) if o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "2" => Ok(()),
        Ok(o) => Err(format!(
            "the test program built but failed when run: {}",
            String::from_utf8_lossy(&o.stderr)
                .lines()
                .next()
                .unwrap_or("")
        )),
        Err(e) => Err(format!("the test program built but doesn't start: {e}")),
    }
}

/// The line of compiler output that explains the failure, plus advice for
/// failures with a known fix.
fn compile_error(stderr: &str) -> String {
    let line = stderr
        .lines()
        .find(|l| l.contains("error"))
        .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("no error message")
        .trim();
    let mut text: String = line.chars().take(240).collect();
    if line.contains("STL1000") || line.contains("Unexpected compiler version") {
        text.push_str(" (your LLVM is older than your Visual Studio: install a newer LLVM)");
    } else if line.contains("-std=c++20") {
        text.push_str(
            " (your compiler is too old for C++20: update it, or set std = \"c++17\" in cxpm.toml)",
        );
    }
    text
}

pub fn doctor(json: bool) -> Result<()> {
    let cxx = env::var("CXX").unwrap_or_else(|_| "c++".to_string());
    let mut checks = Vec::new();

    let compiler = version(&cxx)
        .map_err(|e| format!("`{cxx}` {e} (set CXX to use another compiler)"))
        .and_then(|v| compiles(&cxx, &[]).map(|_| v));
    let compiler_ok = compiler.is_ok();
    let mingw = cfg!(windows) && crate::project::targets_mingw(&cxx);
    let old_llvm = compiler
        .as_ref()
        .is_err_and(|e| e.contains("install a newer LLVM"));
    checks.push(Check {
        tool: Some(if old_llvm {
            Tool::NewerLlvm
        } else {
            Tool::Compiler
        }),
        name: "C++ compiler",
        need: Need::Required,
        result: compiler.map(|v| format!("{v} (`{cxx}`; compiles and runs a test program)")),
    });
    if compiler_ok && mingw {
        checks.push(Check {
            tool: None,
            name: "sanitizers",
            need: Need::Optional,
            result: Err("not available with MinGW; debug builds run without them".into()),
        });
    } else if compiler_ok {
        // Windows: the flags cxpm's sanitized builds use there (see plan.rs).
        let flags: &[&str] = if cfg!(windows) {
            &[
                "-fsanitize=address,undefined",
                "-D_DISABLE_STL_ANNOTATION",
                "-D_DLL",
                "-Qunused-arguments",
            ]
        } else {
            &["-fsanitize=address,undefined"]
        };
        checks.push(Check {
            tool: Some(Tool::Sanitizers),
            name: "sanitizers",
            need: Need::Recommended,
            result: compiles(&cxx, flags)
                .map(|_| "work (debug builds catch memory bugs)".into())
                .map_err(|e| format!("{e}; or set `sanitize = false` in cxpm.toml")),
        });
    }
    checks.push(Check {
        tool: None,
        name: "ninja",
        need: Need::Optional,
        result: Ok(match version("ninja") {
            Ok(v) => format!("{v} (on PATH)"),
            Err(_) => format!(
                "not installed; cxpm downloads ninja {} on the first build",
                tools::NINJA_VERSION
            ),
        }),
    });
    for (tool, name, need, note) in [
        (
            Tool::Cmake,
            "cmake",
            Need::Recommended,
            "builds most libraries",
        ),
        (Tool::Git, "git", Need::Required, "downloads libraries"),
        (Tool::Curl, "curl", Need::Required, "downloads libraries"),
        (Tool::Tar, "tar", Need::Required, "unpacks libraries"),
        (
            Tool::PkgConfig,
            "pkg-config",
            Need::Optional,
            "link details for some libraries",
        ),
        (
            Tool::ClangFormat,
            "clang-format",
            Need::Optional,
            "only for `cxpm fmt`, the code formatter",
        ),
    ] {
        let found = match tool {
            // Also where LLVM installs it on Windows, off PATH.
            Tool::ClangFormat => version_at(crate::wintools::clang_format()),
            _ => version(name),
        };
        checks.push(Check {
            tool: Some(tool),
            name,
            need,
            result: found.map_err(|e| format!("{e} ({note})")),
        });
    }

    let me = env::current_exe().ok();
    let me_text = me
        .as_deref()
        .map(Path::display)
        .map(|d| d.to_string())
        .unwrap_or_default();
    let cache = Store::default_root().ok().map(|p| p.display().to_string());

    // Another program called `cxpm` (libXpm ships one) must not come first.
    let path_conflict = match (
        me.as_ref().and_then(|p| p.canonicalize().ok()),
        tools::find_on_path("cxpm", &env::var_os("PATH").unwrap_or_default())
            .and_then(|p| p.canonicalize().ok()),
    ) {
        (Some(me), Some(first)) if me != first => {
            let dir = me
                .parent()
                .map(Path::display)
                .map(|d| d.to_string())
                .unwrap_or_default();
            // libXpm's XPM checker (on many Linux desktops) is also called cxpm.
            let what = if cfg!(unix) && first.starts_with("/usr") {
                " (probably libXpm's image checker, a different program)"
            } else {
                ""
            };
            let fix = if cfg!(windows) {
                format!("$env:PATH = \"{dir};$env:PATH\"")
            } else {
                format!("export PATH=\"{dir}:$PATH\"")
            };
            Some((format!("{}{what}", first.display()), dir, fix))
        }
        _ => None,
    };

    // What cxpm needs, and what only one feature needs: separate commands, so
    // a new user isn't told to install the optional ones.
    let missing_where = |optional: bool| -> Vec<Tool> {
        checks
            .iter()
            .filter(|c| c.result.is_err() && (c.need == Need::Optional) == optional)
            .filter_map(|c| c.tool)
            .collect()
    };
    let (needed, optional) = (missing_where(false), missing_where(true));
    let required_missing = checks
        .iter()
        .any(|c| c.result.is_err() && c.need == Need::Required);
    let os_release = fs::read_to_string("/etc/os-release").ok();
    let manager = Manager::detect(env::consts::OS, os_release.as_deref());
    let setup = Setup {
        mingw,
        msys2: if mingw {
            crate::wintools::msys2_of(&cxx)
        } else {
            None
        },
    };
    let (install, install_optional) = match manager {
        Some(m) => install_commands(m, &needed, &optional, setup),
        None => (vec![], vec![]),
    };
    let status = |c: &Check| match (&c.result, c.need) {
        (Ok(_), _) => "ok",
        (Err(_), Need::Optional) => "optional",
        (Err(_), Need::Recommended) => "WARN",
        (Err(_), Need::Required) => "MISSING",
    };

    if json {
        // One object on stdout, for scripts and AI agents.
        let value = serde_json::json!({
            "cxpm": env!("CARGO_PKG_VERSION"),
            "path": me_text,
            "cache": cache,
            "checks": checks.iter().map(|c| serde_json::json!({
                "name": c.name,
                "status": match status(c) { "ok" => "ok", "optional" => "optional", "WARN" => "warn", _ => "missing" },
                "detail": match &c.result { Ok(v) | Err(v) => v },
            })).collect::<Vec<_>>(),
            "path_conflict": path_conflict.as_ref().map(|(other, dir, fix)| serde_json::json!({
                "found": other, "cxpm_dir": dir, "fix": fix,
            })),
            "install": install,
            "install_optional": install_optional,
            "ready": !required_missing,
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
        if required_missing {
            bail!("cxpm can't build projects until the missing tools are installed");
        }
        return Ok(());
    }

    eprintln!("cxpm {} ({me_text})", env!("CARGO_PKG_VERSION"));
    if let Some(cache) = &cache {
        eprintln!("cache: {cache}");
    }
    eprintln!();
    for c in &checks {
        let text = match &c.result {
            Ok(v) | Err(v) => v.as_str(),
        };
        eprintln!("  {:<10}{:<14}{text}", status(c), c.name);
    }
    if let Some((other, dir, fix)) = &path_conflict {
        eprintln!(
            "\n  WARN      `cxpm` on your PATH is {other}, not this cxpm.\n            \
             Put {dir} first on PATH, for example: {fix}"
        );
    }
    eprintln!();
    if checks.iter().all(|c| c.result.is_ok()) {
        eprintln!("Everything cxpm uses is installed.");
        return Ok(());
    }
    let only_optional = checks
        .iter()
        .all(|c| c.result.is_ok() || c.need == Need::Optional);
    for line in advice(
        only_optional,
        manager.is_some(),
        &install,
        &install_optional,
    ) {
        eprintln!("{line}");
    }
    if required_missing {
        bail!("cxpm can't build projects until the MISSING tools are installed");
    }
    Ok(())
}

/// What doctor says after the checks, when something is missing: how to
/// install what cxpm needs, then (apart) the optional tools.
fn advice(
    only_optional: bool,
    have_manager: bool,
    install: &[String],
    install_optional: &[String],
) -> Vec<String> {
    let mut lines = Vec::new();
    if only_optional {
        lines.push("Everything cxpm needs is installed.".to_string());
    }
    if !have_manager {
        lines.push(
            if only_optional {
                "Optional tools can be installed with your system's package manager."
            } else {
                "Install the missing tools with your system's package manager."
            }
            .to_string(),
        );
        return lines;
    }
    if !install.is_empty() {
        lines.push("To install what's missing:".to_string());
        lines.extend(install.iter().map(|c| format!("  {c}")));
    }
    if !install_optional.is_empty() {
        lines.push("Optional, only if you want them (cxpm works without):".to_string());
        lines.extend(install_optional.iter().map(|c| format!("  {c}")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_package_managers() {
        let detect = |text: &str| Manager::detect("linux", Some(text));
        assert_eq!(detect("ID=ubuntu\nID_LIKE=debian\n"), Some(Manager::Apt));
        assert_eq!(
            detect("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            Some(Manager::Apt)
        );
        assert_eq!(detect("ID=arch\n"), Some(Manager::Pacman));
        assert_eq!(
            detect("ID=endeavouros\nID_LIKE=arch\n"),
            Some(Manager::Pacman)
        );
        assert_eq!(
            detect("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n"),
            Some(Manager::Dnf)
        );
        assert_eq!(detect("ID=alpine\n"), None);
        assert_eq!(Manager::detect("linux", None), None);
        assert_eq!(Manager::detect("macos", None), Some(Manager::Brew));
        assert_eq!(Manager::detect("windows", None), Some(Manager::Winget));
    }

    #[test]
    fn compile_errors_are_summarized() {
        let windows = "In file included from check.cpp:1:\n\
            C:/VS/include/yvals_core.h:910:1: error: static assertion failed: error STL1000: \
            Unexpected compiler version, expected Clang 22.0.0 or newer.\n  \
            537 | #define _EMIT_STL_ERROR(NUMBER, MESSAGE) static_assert(false)\n1 error generated.\n";
        let text = compile_error(windows);
        assert!(text.contains("expected Clang 22.0.0 or newer"), "{text}");
        assert!(text.ends_with("install a newer LLVM)"), "{text}");
        // Old MinGW (gcc 8) doesn't know C++20.
        let old_gcc = "g++.exe: error: unrecognized command-line option '-std=c++20'; did you mean '-std=c++2a'?\n";
        assert!(compile_error(old_gcc).ends_with("set std = \"c++17\" in cxpm.toml)"));
        assert_eq!(
            compile_error("check.cpp:1:10: fatal error: iostream: No such file or directory\n"),
            "check.cpp:1:10: fatal error: iostream: No such file or directory"
        );
        assert_eq!(
            compile_error("ld: cannot find -lstdc++\n\n"),
            "ld: cannot find -lstdc++"
        );
    }

    #[test]
    fn one_install_command_per_system() {
        use Tool::*;
        assert_eq!(
            install_command(
                Manager::Apt,
                &[Compiler, Cmake, ClangFormat],
                Setup::default()
            ),
            ["sudo apt install build-essential cmake clang-format"]
        );
        assert_eq!(
            install_command(
                Manager::Pacman,
                &[Cmake, ClangFormat, Sanitizers],
                Setup::default()
            ),
            ["sudo pacman -S --needed cmake clang"]
        );
        assert_eq!(
            install_command(Manager::Brew, &[Compiler, Cmake], Setup::default()),
            ["xcode-select --install", "brew install cmake"]
        );
        let win = install_command(
            Manager::Winget,
            &[Compiler, ClangFormat, Curl],
            Setup::default(),
        );
        assert!(win[0].contains("Visual Studio Build Tools"));
        assert_eq!(win[1], "winget install LLVM.LLVM"); // compiler and clang-format: one package
        assert!(win[2].starts_with("Or use MinGW instead"), "{win:?}");
        assert!(install_command(Manager::Apt, &[Sanitizers], Setup::default()).is_empty());
        assert_eq!(
            install_command(Manager::Winget, &[NewerLlvm], Setup::default()),
            ["winget upgrade LLVM.LLVM"]
        );
    }

    #[test]
    fn optional_tools_are_called_optional() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            advice(true, true, &[], &s(&["winget install LLVM.LLVM"])),
            [
                "Everything cxpm needs is installed.",
                "Optional, only if you want them (cxpm works without):",
                "  winget install LLVM.LLVM"
            ]
        );
        // The needed command never carries the optional tools.
        assert_eq!(
            advice(
                false,
                true,
                &s(&["sudo apt install cmake"]),
                &s(&["sudo apt install clang-format"])
            ),
            [
                "To install what's missing:",
                "  sudo apt install cmake",
                "Optional, only if you want them (cxpm works without):",
                "  sudo apt install clang-format"
            ]
        );
    }

    #[test]
    fn optional_tools_get_their_own_command() {
        use Tool::*;
        let (needed, optional) = install_commands(
            Manager::Apt,
            &[Cmake],
            &[PkgConfig, ClangFormat],
            Setup::default(),
        );
        assert_eq!(needed, ["sudo apt install cmake"]);
        assert_eq!(optional, ["sudo apt install pkg-config clang-format"]);
        // Windows: installing LLVM for the compiler brings clang-format too.
        let (needed, optional) = install_commands(
            Manager::Winget,
            &[Compiler],
            &[ClangFormat],
            Setup::default(),
        );
        assert!(needed.contains(&"winget install LLVM.LLVM".to_string()));
        assert!(optional.is_empty(), "{optional:?}");
    }

    #[test]
    fn mingw_gets_clang_format_without_llvm_taking_over() {
        use Tool::*;
        let msys2 = Setup {
            mingw: true,
            msys2: Some(crate::wintools::Msys2 {
                prefix: "mingw-w64-ucrt-x86_64",
                terminal: "MSYS2 UCRT64",
            }),
        };
        assert_eq!(
            install_command(Manager::Winget, &[ClangFormat], msys2),
            ["In the \"MSYS2 UCRT64\" terminal: pacman -S mingw-w64-ucrt-x86_64-clang-tools-extra"]
        );
        let both = install_command(Manager::Winget, &[ClangFormat, Cmake], msys2);
        assert_eq!(both[1], "winget install Kitware.CMake", "{both:?}");
        assert_eq!(both.len(), 2, "no LLVM: {both:?}");

        // MinGW from somewhere else: LLVM, but cxpm keeps using gcc.
        let other = Setup {
            mingw: true,
            msys2: None,
        };
        let cmds = install_command(Manager::Winget, &[ClangFormat], other);
        assert_eq!(cmds[0], "winget install LLVM.LLVM");
        assert!(cmds[1].contains("keeps using MinGW"), "{cmds:?}");
    }
}
