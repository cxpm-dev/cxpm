//! Finding compilers and tools on Windows, where installers often don't add
//! themselves to PATH, and two toolchains (LLVM + Visual Studio, MinGW) can
//! be installed side by side.

use cxpm_fetch::tools::find_on_path;
use std::env;
use std::path::{Path, PathBuf};

/// The compilers (C++, C) to use when `$CXX` isn't set. clang++ needs Visual
/// Studio's libraries unless it targets MinGW itself, so with g++ also
/// installed and no Visual Studio, MinGW wins (LLVM may be installed only for
/// clang-format).
pub fn pick_compilers(
    have_clang: bool,
    have_gxx: bool,
    visual_studio: bool,
    clang_targets_mingw: impl FnOnce() -> bool,
) -> (&'static str, &'static str) {
    let clang = ("clang++", "clang");
    if !have_gxx || (have_clang && (visual_studio || clang_targets_mingw())) {
        clang
    } else {
        ("g++", "gcc")
    }
}

/// Visual Studio (or its Build Tools) is installed: its installer always
/// leaves vswhere.exe behind.
pub fn visual_studio_installed() -> bool {
    env::var_os("ProgramFiles(x86)")
        .map(|p| {
            Path::new(&p)
                .join("Microsoft Visual Studio/Installer/vswhere.exe")
                .is_file()
        })
        .unwrap_or(false)
}

/// LLVM's default install folder, if it's there (`winget install LLVM.LLVM`
/// doesn't add it to PATH).
pub fn llvm_bin() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let dir = Path::new(&env::var_os("ProgramFiles")?)
        .join("LLVM")
        .join("bin");
    dir.join("clang.exe").is_file().then_some(dir)
}

/// clang-format: on PATH, else in LLVM's install folder (Windows).
pub fn clang_format() -> Option<PathBuf> {
    find_on_path("clang-format", &env::var_os("PATH").unwrap_or_default()).or_else(|| {
        let exe = llvm_bin()?.join("clang-format.exe");
        exe.is_file().then_some(exe)
    })
}

/// An MSYS2 environment, for `pacman` install commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Msys2 {
    /// Package name prefix: `mingw-w64-ucrt-x86_64`.
    pub prefix: &'static str,
    /// The start-menu terminal for it: `MSYS2 UCRT64`.
    pub terminal: &'static str,
}

/// The MSYS2 environment `compiler` (a path to g++.exe) belongs to, if any:
/// `<msys2>/<env>/bin/g++.exe` next to `<msys2>/usr/bin/pacman.exe`.
pub fn msys2_env(compiler: &Path, exists: impl Fn(&Path) -> bool) -> Option<Msys2> {
    let env_dir = compiler.parent()?.parent()?;
    let root = env_dir.parent()?;
    if !exists(&root.join("usr").join("bin").join("pacman.exe")) {
        return None;
    }
    let name = env_dir.file_name()?.to_string_lossy().to_ascii_lowercase();
    Some(match name.as_str() {
        "ucrt64" => Msys2 {
            prefix: "mingw-w64-ucrt-x86_64",
            terminal: "MSYS2 UCRT64",
        },
        "mingw64" => Msys2 {
            prefix: "mingw-w64-x86_64",
            terminal: "MSYS2 MINGW64",
        },
        "clang64" => Msys2 {
            prefix: "mingw-w64-clang-x86_64",
            terminal: "MSYS2 CLANG64",
        },
        _ => return None,
    })
}

/// The MSYS2 environment of the compiler `cxx` (a name on PATH or a path).
pub fn msys2_of(cxx: &str) -> Option<Msys2> {
    let path = find_on_path(cxx, &env::var_os("PATH").unwrap_or_default())
        .or_else(|| Some(PathBuf::from(cxx)).filter(|p| p.is_file()))?;
    msys2_env(&path, Path::is_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mingw_wins_without_visual_studio() {
        let never = || panic!("not asked");
        // Only one installed.
        assert_eq!(pick_compilers(true, false, false, never).0, "clang++");
        assert_eq!(pick_compilers(false, true, false, never).0, "g++");
        // Neither: clang++ (doctor then says what to install).
        assert_eq!(pick_compilers(false, false, false, never).0, "clang++");
        // Both: clang++ with Visual Studio, or when it targets MinGW itself.
        assert_eq!(pick_compilers(true, true, true, never).0, "clang++");
        assert_eq!(pick_compilers(true, true, false, || true).0, "clang++");
        assert_eq!(pick_compilers(true, true, false, || false), ("g++", "gcc"));
    }

    #[test]
    fn msys2_environments() {
        let pacman = |p: &Path| p == Path::new("C:/msys64/usr/bin/pacman.exe");
        let ucrt = msys2_env(Path::new("C:/msys64/ucrt64/bin/g++.exe"), pacman).unwrap();
        assert_eq!(ucrt.prefix, "mingw-w64-ucrt-x86_64");
        assert_eq!(ucrt.terminal, "MSYS2 UCRT64");
        let mingw = msys2_env(Path::new("C:/msys64/MINGW64/bin/g++.exe"), pacman).unwrap();
        assert_eq!(mingw.prefix, "mingw-w64-x86_64");
        // Not MSYS2 (no pacman), or an unknown folder.
        assert!(msys2_env(Path::new("C:/mingw/ucrt64/bin/g++.exe"), pacman).is_none());
        assert!(msys2_env(Path::new("C:/msys64/usr/bin/g++.exe"), pacman).is_none());
    }
}
