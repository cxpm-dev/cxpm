//! `link = [...]` in `cxpm.toml`: prebuilt library files in the project
//! (`libs/libglfw3.a`, `lib/SDL2.lib`) and system libraries (`opengl32`).

use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

/// Windows system libraries by the header that needs them. On other systems
/// these names are skipped, so a cxpm.toml written on Windows still builds.
pub const WINDOWS_LIBS: &[(&str, &str)] = &[
    ("winsock2.h", "ws2_32"),
    ("ws2tcpip.h", "ws2_32"),
    ("mswsock.h", "mswsock"),
    ("iphlpapi.h", "iphlpapi"),
    ("wininet.h", "wininet"),
    ("winhttp.h", "winhttp"),
    ("wincrypt.h", "crypt32"),
    ("bcrypt.h", "bcrypt"),
    ("shlobj.h", "shell32"),
    ("shellapi.h", "shell32"),
    ("shlwapi.h", "shlwapi"),
    ("commdlg.h", "comdlg32"),
    ("commctrl.h", "comctl32"),
    ("objbase.h", "ole32"),
    ("ole2.h", "ole32"),
    ("mmsystem.h", "winmm"),
    ("timeapi.h", "winmm"),
    ("dwmapi.h", "dwmapi"),
    ("psapi.h", "psapi"),
    ("dbghelp.h", "dbghelp"),
    ("setupapi.h", "setupapi"),
    ("gdiplus.h", "gdiplus"),
    ("d3d11.h", "d3d11"),
    ("d3d12.h", "d3d12"),
    ("dxgi.h", "dxgi"),
    ("xinput.h", "xinput"),
    ("dsound.h", "dsound"),
    ("GL/gl.h", "opengl32"),
    ("gl/gl.h", "opengl32"),
];

/// Linux system libraries by the header that needs them (installed with the
/// system's packages). On other systems these names are skipped.
pub const LINUX_LIBS: &[(&str, &str)] = &[
    ("GL/gl.h", "GL"),
    ("GL/glu.h", "GLU"),
    // GLUT's header includes GL/glu.h.
    ("GL/glut.h", "glut"),
    ("GL/glut.h", "GLU"),
    ("GL/freeglut.h", "glut"),
    ("GL/freeglut.h", "GLU"),
    ("GL/glew.h", "GLEW"),
];

/// The Linux system libraries the `includes` need (each once).
pub fn linux_libs_for(includes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for include in includes {
        for (header, lib) in LINUX_LIBS {
            if include == header && !out.iter().any(|l| l == lib) {
                out.push(lib.to_string());
            }
        }
    }
    out
}

/// The Windows system libraries the `includes` need (each once).
pub fn windows_libs_for(includes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for include in includes {
        let lower = include.to_ascii_lowercase();
        for (header, lib) in WINDOWS_LIBS {
            if lower == header.to_ascii_lowercase() && !out.iter().any(|l| l == lib) {
                out.push(lib.to_string());
            }
        }
    }
    out
}

/// Library file extensions (a name with one of these is a file, not a system
/// library name).
const LIB_EXTENSIONS: &[&str] = &["a", "lib", "so", "dylib", "dll", "tbd"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Links {
    /// Library files (absolute), linked by path.
    pub files: Vec<PathBuf>,
    /// Link arguments, in the order written: file paths and `-l<name>`.
    pub args: Vec<String>,
}

/// An entry names a file when it has a folder or a library extension
/// (`libs/libfoo.a`, `foo.lib`); otherwise it's a system library (`gdi32`).
pub fn is_file(entry: &str) -> bool {
    entry.contains('/')
        || entry.contains('\\')
        || Path::new(entry)
            .extension()
            .is_some_and(|e| LIB_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// A shared library (`libfoo.so`, `libfoo.so.1`, `libfoo.dylib`), which the
/// program loads when it starts.
fn is_shared(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    name.ends_with(".so") || name.contains(".so.") || name.ends_with(".dylib")
}

/// Turn `link` entries into files and link arguments. Files are relative to
/// the project and must exist.
pub fn resolve(root: &Path, entries: &[String]) -> Result<Links> {
    let mut links = Links::default();
    for entry in entries {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if is_file(entry) {
            let path = root.join(entry);
            if !path.is_file() {
                bail!(
                    "cxpm.toml: `link` names {entry}, which doesn't exist (paths are relative to {})",
                    root.display()
                );
            }
            if !links.files.contains(&path) {
                links.args.push(path.display().to_string());
                if !cfg!(windows) && is_shared(&path) {
                    // Shared libraries are found at run time by their
                    // folder, so programs start from anywhere (Windows
                    // copies the DLLs instead).
                    if let Some(dir) = path.parent() {
                        let rpath = format!("-Wl,-rpath,{}", dir.display());
                        if !links.args.contains(&rpath) {
                            links.args.push(rpath);
                        }
                    }
                }
                links.files.push(path);
            }
        } else {
            let name = entry.strip_prefix("-l").unwrap_or(entry);
            let windows_only = WINDOWS_LIBS
                .iter()
                .any(|(_, l)| l.eq_ignore_ascii_case(name))
                || [
                    "gdi32", "user32", "kernel32", "advapi32", "uuid", "comdlg32", "winspool",
                ]
                .contains(&name.to_ascii_lowercase().as_str());
            let linux_only = LINUX_LIBS.iter().any(|(_, l)| *l == name);
            if (windows_only && !cfg!(windows)) || (linux_only && !cfg!(target_os = "linux")) {
                continue;
            }
            let arg = format!("-l{name}");
            if !links.args.contains(&arg) {
                links.args.push(arg);
            }
        }
    }
    Ok(links)
}

/// Folders that may hold the DLLs a program linked against `files` needs at
/// run time: each file's folder, and a `bin` folder next to it (SDL, SFML
/// and GLFW downloads put `.dll`s in `bin/` and import libraries in `lib/`).
pub fn dll_dirs(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for file in files {
        let Some(dir) = file.parent() else { continue };
        for d in [dir.to_path_buf(), dir.with_file_name("bin")] {
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    dirs
}

/// Copy every `.dll` in `dirs` into `dest` (when missing or changed), so the
/// programs there start without PATH changes. Returns how many were copied.
pub fn copy_dlls(dirs: &[PathBuf], dest: &Path) -> Result<usize> {
    let mut copied = 0;
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let is_dll = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dll"));
            if !is_dll || !path.is_file() {
                continue;
            }
            let target = dest.join(path.file_name().unwrap());
            let same = |a: &Path, b: &Path| {
                let (Ok(a), Ok(b)) = (fs::metadata(a), fs::metadata(b)) else {
                    return false;
                };
                a.len() == b.len() && a.modified().ok() <= b.modified().ok()
            };
            if !same(&path, &target) {
                fs::create_dir_all(dest)?;
                fs::copy(&path, &target)?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_system_libraries() {
        assert!(is_file("libs/libglfw3.a"));
        assert!(is_file(r"lib\SDL2.lib"));
        assert!(is_file("libfoo.a"));
        assert!(is_file("SDL2.DLL"));
        assert!(!is_file("opengl32"));
        assert!(!is_file("-lgdi32"));
        assert!(!is_file("stdc++fs"));

        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("libs")).unwrap();
        fs::write(tmp.path().join("libs/libglfw3.a"), "").unwrap();
        let entries: Vec<String> = ["libs/libglfw3.a", "glfw", "-lpng", "glfw", ""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let links = resolve(tmp.path(), &entries).unwrap();
        let file = tmp.path().join("libs/libglfw3.a");
        assert_eq!(links.files, std::slice::from_ref(&file));
        assert_eq!(
            links.args,
            [file.display().to_string(), "-lglfw".into(), "-lpng".into()]
        );

        let err = resolve(tmp.path(), &["libs/missing.a".to_string()]).unwrap_err();
        assert!(
            err.to_string()
                .contains("libs/missing.a, which doesn't exist"),
            "{err}"
        );
    }

    #[test]
    fn shared_libraries_are_found_at_run_time() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("libs/greet/lib");
        fs::create_dir_all(&lib).unwrap();
        for f in ["libgreet.so", "libgreet.so.1", "libother.a"] {
            fs::write(lib.join(f), "").unwrap();
        }
        let entries: Vec<String> = [
            "libs/greet/lib/libgreet.so",
            "libs/greet/lib/libgreet.so.1",
            "libs/greet/lib/libother.a",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let links = resolve(tmp.path(), &entries).unwrap();
        let rpath = format!("-Wl,-rpath,{}", lib.display());
        let count = links.args.iter().filter(|a| **a == rpath).count();
        if cfg!(windows) {
            assert_eq!(count, 0, "{:?}", links.args);
        } else {
            assert_eq!(count, 1, "once per folder: {:?}", links.args);
        }
        assert_eq!(links.files.len(), 3);
        assert!(is_shared(Path::new("libfoo.dylib")));
        assert!(!is_shared(Path::new("libfoo.a")));
        assert!(!is_shared(Path::new("libsomething.a")));
    }

    #[test]
    fn dlls_are_copied_from_the_library_and_bin_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let sdl = tmp.path().join("libs/SDL2");
        fs::create_dir_all(sdl.join("lib")).unwrap();
        fs::create_dir_all(sdl.join("bin")).unwrap();
        fs::write(sdl.join("lib/libSDL2.dll.a"), "").unwrap();
        fs::write(sdl.join("bin/SDL2.dll"), "dll").unwrap();
        fs::write(sdl.join("bin/readme.txt"), "").unwrap();

        let dirs = dll_dirs(&[sdl.join("lib/libSDL2.dll.a")]);
        assert_eq!(dirs, [sdl.join("lib"), sdl.join("bin")]);
        let out = tmp.path().join("build/debug");
        assert_eq!(copy_dlls(&dirs, &out).unwrap(), 1);
        assert_eq!(fs::read_to_string(out.join("SDL2.dll")).unwrap(), "dll");
        assert!(!out.join("readme.txt").exists());
        assert_eq!(
            copy_dlls(&dirs, &out).unwrap(),
            0,
            "unchanged: not copied again"
        );
    }

    #[test]
    fn linux_libraries_from_includes() {
        let includes: Vec<String> = ["GL/glut.h", "GL/gl.h", "GL/freeglut.h", "vector"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(linux_libs_for(&includes), ["glut", "GLU", "GL"]);
        // Written on Linux, built elsewhere: the Linux names are skipped.
        let tmp = tempfile::tempdir().unwrap();
        let links = resolve(tmp.path(), &["GLU".to_string(), "m".to_string()]).unwrap();
        if cfg!(target_os = "linux") {
            assert_eq!(links.args, ["-lGLU", "-lm"]);
        } else {
            assert_eq!(links.args, ["-lm"]);
        }
    }

    #[test]
    fn windows_libraries_from_includes() {
        let includes: Vec<String> = ["winsock2.h", "ws2tcpip.h", "GL/gl.h", "vector"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(windows_libs_for(&includes), ["ws2_32", "opengl32"]);
        // Written on Windows, built elsewhere: the Windows names are skipped.
        let tmp = tempfile::tempdir().unwrap();
        let links = resolve(tmp.path(), &["ws2_32".to_string(), "m".to_string()]).unwrap();
        if cfg!(windows) {
            assert_eq!(links.args, ["-lws2_32", "-lm"]);
        } else {
            assert_eq!(links.args, ["-lm"]);
        }
    }
}
