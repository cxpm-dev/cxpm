//! Build tools cxpm can download for itself, so users don't install them by hand.
//!
//! A tool is one official release binary, pinned by version and sha256, kept
//! in `$CXPM_HOME/tools/<name>-<version>/`. Downloaded once, then used offline.

use crate::{FetchError, Store, io_err, msg, run, sha256_file};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A pinned release of a tool: a zip archive holding one executable, or a
/// whole archive (`whole`) kept as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub version: &'static str,
    pub url: String,
    pub sha256: &'static str,
    /// The executable's name inside the zip, and on disk; for a whole
    /// archive, its path inside the unpacked archive.
    pub file: &'static str,
    /// Unpack the whole archive (`.zip` or `.tar.gz`), not one file.
    pub whole: bool,
}

pub const CMAKE3_VERSION: &str = "3.31.12";

/// The official CMake 3.31 release for `os`/`arch`: for projects that ask for
/// behavior CMake 4 removed. None where Kitware publishes no binary.
pub fn cmake3(os: &str, arch: &str) -> Option<Tool> {
    let (asset, sha256, file) = match (os, arch) {
        ("linux", "x86_64") => (
            "cmake-3.31.12-linux-x86_64.tar.gz",
            "0dc2e9a6860f06bf10bd8fadc03e35d9eeb4df46e33763a7e480e987758f385c",
            "cmake-3.31.12-linux-x86_64/bin/cmake",
        ),
        ("linux", "aarch64") => (
            "cmake-3.31.12-linux-aarch64.tar.gz",
            "83f8fd91d2038a56556e1400390fcfe42f79602940c494f6c6f1cdae7f9e7f40",
            "cmake-3.31.12-linux-aarch64/bin/cmake",
        ),
        ("macos", _) => (
            "cmake-3.31.12-macos-universal.tar.gz",
            "799af7fd545db9bf1b9cfe72f8095880e727a2d4e0df0e3dffc3bc7b95c2d3b0",
            "cmake-3.31.12-macos-universal/CMake.app/Contents/bin/cmake",
        ),
        ("windows", "x86_64") => (
            "cmake-3.31.12-windows-x86_64.zip",
            "0c4baa40f28b3f8225eb3fdf6946c987b4fe901403b4eaf2fbbd9378100aaa0c",
            "cmake-3.31.12-windows-x86_64/bin/cmake.exe",
        ),
        ("windows", "aarch64") => (
            "cmake-3.31.12-windows-arm64.zip",
            "e4160c1842dea858ad376ff2ec17587104515b51714eca5963b8bdd798105553",
            "cmake-3.31.12-windows-arm64/bin/cmake.exe",
        ),
        _ => return None,
    };
    Some(Tool {
        name: "cmake",
        version: CMAKE3_VERSION,
        url: format!(
            "https://github.com/Kitware/CMake/releases/download/v{CMAKE3_VERSION}/{asset}"
        ),
        sha256,
        file,
        whole: true,
    })
}

pub const NINJA_VERSION: &str = "1.13.2";

/// The official ninja release for `os`/`arch` (`std::env::consts` values),
/// or None where ninja publishes no binary.
pub fn ninja(os: &str, arch: &str) -> Option<Tool> {
    let (asset, sha256) = match (os, arch) {
        ("linux", "x86_64") => (
            "ninja-linux.zip",
            "5749cbc4e668273514150a80e387a957f933c6ed3f5f11e03fb30955e2bbead6",
        ),
        ("linux", "aarch64") => (
            "ninja-linux-aarch64.zip",
            "fd2cacc8050a7f12a16a2e48f9e06fca5c14fc4c2bee2babb67b58be17a607fc",
        ),
        // A universal binary: Intel and Apple silicon.
        ("macos", _) => (
            "ninja-mac.zip",
            "c99048673aa765960a99cf10c6ddb9f1fad506099ff0a0e137ad8960a88f321b",
        ),
        ("windows", "x86_64") => (
            "ninja-win.zip",
            "07fc8261b42b20e71d1720b39068c2e14ffcee6396b76fb7a795fb460b78dc65",
        ),
        ("windows", "aarch64") => (
            "ninja-winarm64.zip",
            "e52f0bdef9dfb1003229dbd6508a508c4073fd017247002adc66e5e806cb0391",
        ),
        _ => return None,
    };
    Some(Tool {
        name: "ninja",
        version: NINJA_VERSION,
        url: format!(
            "https://github.com/ninja-build/ninja/releases/download/v{NINJA_VERSION}/{asset}"
        ),
        sha256,
        file: if os == "windows" {
            "ninja.exe"
        } else {
            "ninja"
        },
        whole: false,
    })
}

/// The program `name` would start: the first match in the directories of
/// `path` (a `PATH`-style list). On Windows only `name.exe`, like
/// `std::process::Command` (a `pkg-config` Perl script without `.exe` can't run).
pub fn find_on_path(name: &str, path: &OsStr) -> Option<PathBuf> {
    let file = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(path)
        .map(|dir| dir.join(&file))
        .find(|p| p.is_file())
}

impl Store {
    /// Where `tool` lives once downloaded.
    pub fn tool_path(&self, tool: &Tool) -> PathBuf {
        self.root
            .join("tools")
            .join(format!("{}-{}", tool.name, tool.version))
            .join(tool.file)
    }

    /// The tool's executable, downloading and verifying it the first time.
    pub fn tool(&self, tool: &Tool) -> Result<PathBuf, FetchError> {
        let path = self.tool_path(tool);
        if path.is_file() {
            return Ok(path);
        }
        let tmp = self.temp_dir()?;
        let archive = tmp.path().join(if tool.url.ends_with(".zip") {
            "archive.zip"
        } else {
            "archive.tar.gz"
        });
        download(&tool.url, &archive, true)?;
        let actual = sha256_file(&archive)?;
        if !actual.eq_ignore_ascii_case(tool.sha256) {
            return Err(msg(format!(
                "checksum mismatch for {}\n  expected: {}\n  actual:   {actual}",
                tool.url, tool.sha256
            )));
        }
        let staged = tmp.path().join("dir");
        fs::create_dir(&staged).map_err(io_err("creating a temporary directory"))?;
        if tool.whole {
            if tool.url.ends_with(".zip") {
                let zip = fs::read(&archive).map_err(io_err("reading the download"))?;
                unzip_all(&zip, &staged).map_err(|e| msg(format!("{}: {e}", tool.url)))?;
            } else {
                run(Command::new("tar")
                    .arg("xzf")
                    .arg(&archive)
                    .arg("-C")
                    .arg(&staged))?;
            }
            if !staged.join(tool.file).is_file() {
                return Err(msg(format!("{}: no {} inside", tool.url, tool.file)));
            }
        } else {
            let zip = fs::read(&archive).map_err(io_err("reading the download"))?;
            let bytes =
                unzip_file(&zip, tool.file).map_err(|e| msg(format!("{}: {e}", tool.url)))?;
            let exe = staged.join(tool.file);
            fs::write(&exe, bytes).map_err(io_err(format!("writing {}", exe.display())))?;
            make_executable(&exe)?;
        }

        // The folder named after the tool and version holds what was staged.
        let dir = self
            .root
            .join("tools")
            .join(format!("{}-{}", tool.name, tool.version));
        fs::create_dir_all(dir.parent().unwrap()).map_err(io_err("creating the tools folder"))?;
        // Another process may have finished first; then keep theirs.
        if let Err(e) = fs::rename(&staged, dir)
            && !path.is_file()
        {
            return Err(io_err(format!("moving {} into place", tool.name))(e));
        }
        Ok(path)
    }
}

/// Download with curl. A server that doesn't answer is given up on after
/// about a minute; sooner when not `patient` (there is another place to try).
pub(crate) fn download(url: &str, to: &Path, patient: bool) -> Result<(), FetchError> {
    run(Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            // Servers like GitHub's archive service sometimes answer 5xx for
            // a while; curl retries those (not 404s), waiting between tries.
            "--retry",
            if patient { "4" } else { "1" },
            "--retry-delay",
            "3",
            // No new try after this many seconds (a running one may finish).
            "--retry-max-time",
            "60",
            // curl's own limit is over two minutes per try.
            "--connect-timeout",
            "15",
            // Connected, but nothing arrives for a minute.
            "--speed-limit",
            "1",
            "--speed-time",
            "60",
            "-o",
        ])
        .arg(to)
        .arg(url))
    .map(|_| ())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), FetchError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(io_err(format!("making {} executable", path.display())))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), FetchError> {
    Ok(())
}

/// One file or folder in a zip archive.
struct ZipEntry<'a> {
    name: &'a [u8],
    method: usize,
    size: usize,
    /// The compressed bytes.
    data: &'a [u8],
    /// Unix permission bits and file type, when a Unix tool made the archive.
    mode: Option<u32>,
}

impl ZipEntry<'_> {
    fn name(&self) -> String {
        String::from_utf8_lossy(self.name).into_owned()
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        let bytes = match self.method {
            0 => self.data.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(self.data, self.size)
                .map_err(|e| format!("cannot decompress `{}`: {e:?}", self.name()))?,
            m => return Err(format!("unsupported zip compression method {m}")),
        };
        if bytes.len() != self.size {
            return Err(format!("`{}` has the wrong size", self.name()));
        }
        Ok(bytes)
    }
}

/// The entries of a zip archive (stored or deflated, not zip64). Enough for
/// release and source archives; not a general zip reader.
fn zip_entries(zip: &[u8]) -> Result<Vec<ZipEntry<'_>>, String> {
    let u16_at = |i: usize| -> Result<usize, String> {
        zip.get(i..i + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            .ok_or_else(|| "truncated zip".to_string())
    };
    let u32_at = |i: usize| -> Result<usize, String> {
        zip.get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "truncated zip".to_string())
    };
    // The end-of-central-directory record is the last thing in the file.
    let eocd = (0..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .ok_or("not a zip archive")?;
    let count = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)?;
    if count == 0xFFFF || at == 0xFFFF_FFFF {
        return Err("zip64 archives are not supported".into());
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if !zip.get(at..).is_some_and(|z| z.starts_with(b"PK\x01\x02")) {
            return Err("corrupt zip directory".into());
        }
        let made_by_unix = zip.get(at + 5) == Some(&3);
        let method = u16_at(at + 10)?;
        let packed = u32_at(at + 20)?;
        let size = u32_at(at + 24)?;
        let name_len = u16_at(at + 28)?;
        let attrs = u32_at(at + 38)?;
        let name = zip
            .get(at + 46..at + 46 + name_len)
            .ok_or("truncated zip")?;
        let local = u32_at(at + 42)?;
        at += 46 + name_len + u16_at(at + 30)? + u16_at(at + 32)?;
        if packed == 0xFFFF_FFFF || size == 0xFFFF_FFFF || local == 0xFFFF_FFFF {
            return Err("zip64 archives are not supported".into());
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let data = zip.get(start..start + packed).ok_or("truncated zip")?;
        entries.push(ZipEntry {
            name,
            method,
            size,
            data,
            mode: made_by_unix.then_some((attrs >> 16) as u32),
        });
    }
    Ok(entries)
}

/// The contents of the file called `name` in a zip archive.
pub fn unzip_file(zip: &[u8], name: &str) -> Result<Vec<u8>, String> {
    zip_entries(zip)?
        .into_iter()
        .find(|e| e.name == name.as_bytes())
        .ok_or_else(|| format!("`{name}` is not in the archive"))?
        .bytes()
}

/// Unpack a whole zip archive into `dest`. Refuses entries that would land
/// outside `dest` and symbolic links; keeps Unix executable bits.
pub fn unzip_all(zip: &[u8], dest: &Path) -> Result<(), String> {
    for entry in zip_entries(zip)? {
        let name = entry.name();
        // Zip paths use `/`; some Windows tools write `\`.
        let parts: Vec<&str> = name
            .split(['/', '\\'])
            .filter(|p| !p.is_empty() && *p != ".")
            .collect();
        let unsafe_part = |p: &&str| *p == ".." || p.contains(':');
        if name.starts_with(['/', '\\']) || parts.iter().any(unsafe_part) {
            return Err(format!("unsafe path in zip archive: `{name}`"));
        }
        let path = parts
            .iter()
            .fold(dest.to_path_buf(), |p, part| p.join(part));
        const TYPE: u32 = 0o170000;
        let mode = entry.mode.unwrap_or(0);
        if mode & TYPE == 0o120000 {
            return Err(format!(
                "symbolic links in zip archives are not supported: `{name}`"
            ));
        }
        if name.ends_with(['/', '\\']) || mode & TYPE == 0o040000 {
            fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&path, entry.bytes()?).map_err(|e| format!("{}: {e}", path.display()))?;
        #[cfg(unix)]
        if mode & 0o111 != 0 {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip with one file per entry, compressed with `method` (0 or 8).
    fn make_zip(files: &[(&str, &[u8])], method: u16) -> Vec<u8> {
        let files: Vec<_> = files.iter().map(|&(n, c)| (n, c, None)).collect();
        make_zip_with_modes(&files, method)
    }

    /// Like [`make_zip`]; entries with a mode are marked as made on Unix.
    fn make_zip_with_modes(files: &[(&str, &[u8], Option<u32>)], method: u16) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for &(name, content, mode) in files {
            let data = match method {
                0 => content.to_vec(),
                _ => miniz_oxide::deflate::compress_to_vec(content, 6),
            };
            let offset = out.len() as u32;
            let header = |sig: &[u8], central_entry: bool| {
                let mut h = sig.to_vec();
                if central_entry {
                    let host: u16 = if mode.is_some() { 3 } else { 0 };
                    h.extend((20 | host << 8).to_le_bytes()); // made by
                }
                h.extend(20u16.to_le_bytes()); // version needed
                h.extend(0u16.to_le_bytes()); // flags
                h.extend(method.to_le_bytes());
                h.extend([0u8; 4]); // time, date
                h.extend(0u32.to_le_bytes()); // crc (not checked)
                h.extend((data.len() as u32).to_le_bytes());
                h.extend((content.len() as u32).to_le_bytes());
                h.extend((name.len() as u16).to_le_bytes());
                h.extend(0u16.to_le_bytes()); // extra
                if central_entry {
                    h.extend([0u8; 6]); // comment len, disk, internal attrs
                    h.extend((mode.unwrap_or(0) << 16).to_le_bytes()); // external attrs
                    h.extend(offset.to_le_bytes());
                }
                h.extend(name.as_bytes());
                h
            };
            out.extend(header(b"PK\x03\x04", false));
            out.extend(&data);
            central.extend(header(b"PK\x01\x02", true));
        }
        let cd_offset = out.len() as u32;
        out.extend(&central);
        out.extend(b"PK\x05\x06");
        out.extend([0u8; 4]); // disk numbers
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend(cd_offset.to_le_bytes());
        out.extend(0u16.to_le_bytes()); // comment
        out
    }

    #[test]
    fn unzips_stored_and_deflated_files() {
        let big = b"ninja ".repeat(1000);
        for method in [0, 8] {
            let zip = make_zip(&[("README", b"hi"), ("ninja", &big)], method);
            assert_eq!(unzip_file(&zip, "ninja").unwrap(), big);
            assert_eq!(unzip_file(&zip, "README").unwrap(), b"hi");
            assert!(
                unzip_file(&zip, "nope")
                    .unwrap_err()
                    .contains("not in the archive")
            );
        }
        assert_eq!(
            unzip_file(b"garbage", "x").unwrap_err(),
            "not a zip archive"
        );
        let zip = make_zip(&[("ninja", &big)], 8);
        assert!(unzip_file(&zip[..zip.len() - 30], "ninja").is_err());
    }

    #[test]
    fn ninja_releases_exist_for_common_platforms() {
        for (os, arch) in [
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("macos", "aarch64"),
            ("macos", "x86_64"),
            ("windows", "x86_64"),
        ] {
            let t = ninja(os, arch).unwrap();
            assert!(t.url.ends_with(".zip") && t.url.contains(NINJA_VERSION));
            assert_eq!(t.sha256.len(), 64);
        }
        assert_eq!(ninja("windows", "x86_64").unwrap().file, "ninja.exe");
        assert!(ninja("freebsd", "x86_64").is_none());
    }

    #[test]
    fn finds_programs_on_a_path_list() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let exe = if cfg!(windows) { "tool.exe" } else { "tool" };
        fs::write(b.path().join(exe), "").unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        assert_eq!(find_on_path("tool", &path), Some(b.path().join(exe)));
        assert_eq!(find_on_path("other", &path), None);
        // Windows: a file without .exe isn't a program Command can start.
        fs::write(a.path().join("script"), "").unwrap();
        assert_eq!(
            find_on_path("script", &path).is_some(),
            !cfg!(windows),
            "extensionless files only count outside Windows"
        );
    }

    fn file_url(path: &Path) -> String {
        let p = path.display().to_string().replace('\\', "/");
        if p.starts_with('/') {
            format!("file://{p}")
        } else {
            format!("file:///{p}")
        }
    }

    #[test]
    fn unzips_whole_archives() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = make_zip_with_modes(
            &[
                ("lib-1.0/", b"", Some(0o040755)),
                ("lib-1.0/include/lib.h", b"int f();", Some(0o100644)),
                ("lib-1.0/configure", b"#!/bin/sh", Some(0o100755)),
                ("lib-1.0\\win\\note.txt", b"hi", None),
            ],
            8,
        );
        unzip_all(&zip, tmp.path()).unwrap();
        let root = tmp.path().join("lib-1.0");
        assert_eq!(fs::read(root.join("include/lib.h")).unwrap(), b"int f();");
        assert_eq!(fs::read(root.join("win/note.txt")).unwrap(), b"hi");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &str| fs::metadata(root.join(p)).unwrap().permissions().mode();
            assert_ne!(mode("configure") & 0o111, 0);
            assert_eq!(mode("include/lib.h") & 0o111, 0);
        }
    }

    #[test]
    fn unzip_refuses_unsafe_entries() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["../evil", "a/../../evil", "/abs", "C:/x", "a\\..\\..\\evil"] {
            let zip = make_zip(&[(name, b"x")], 0);
            let err = unzip_all(&zip, tmp.path()).unwrap_err();
            assert!(err.contains("unsafe path"), "{name}: {err}");
        }
        let link = make_zip_with_modes(&[("l", b"target", Some(0o120777))], 0);
        assert!(
            unzip_all(&link, tmp.path())
                .unwrap_err()
                .contains("symbolic")
        );
        assert!(!tmp.path().join("evil").exists());
        assert!(!tmp.path().parent().unwrap().join("evil").exists());
    }

    #[test]
    fn fetches_zip_dependencies() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("lib.zip");
        fs::write(
            &zip_path,
            make_zip(&[("lib-1.0/include/lib.h", b"int f();")], 8),
        )
        .unwrap();
        let sha = sha256_file(&zip_path).unwrap();
        let store = Store::new(tmp.path().join("home"));
        let source = crate::Source::Url {
            url: file_url(&zip_path),
            sha256: Some(sha.clone()),
            mirrors: vec![],
        };
        let got = store.fetch("lib", &source, None).unwrap();
        assert_eq!(got.pin.as_deref(), Some(sha.as_str()));

        // A SHA-512 (as vcpkg records them) is checked too; the pin stays SHA-256.
        let sha512 = crate::sha512_file(&zip_path).unwrap();
        let other = Store::new(tmp.path().join("home2"));
        let by_512 = crate::Source::Url {
            url: file_url(&zip_path),
            sha256: Some(sha512.clone()),
            mirrors: vec![],
        };
        assert!(by_512.spec().ends_with(&format!("#sha512={sha512}")));
        let got512 = other.fetch("lib", &by_512, None).unwrap();
        assert_eq!(got512.pin.as_deref(), Some(sha.as_str()));
        let wrong = crate::Source::Url {
            url: file_url(&zip_path),
            sha256: Some("0".repeat(128)),
            mirrors: vec![],
        };
        let err = Store::new(tmp.path().join("home3"))
            .fetch("lib", &wrong, None)
            .unwrap_err();
        assert!(err.to_string().contains("checksum mismatch"), "{err}");
        // The single top-level folder becomes the package root, as with tarballs.
        assert!(
            got.dir.join("include/lib.h").is_file(),
            "{}",
            got.dir.display()
        );
    }

    #[test]
    fn downloads_a_tool_once_and_checks_it() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("t.zip");
        fs::write(
            &zip_path,
            make_zip(&[("mytool", b"#!/bin/sh\necho hi\n")], 8),
        )
        .unwrap();
        let sha = Box::leak(sha256_file(&zip_path).unwrap().into_boxed_str());
        let store = Store::new(tmp.path().join("home"));
        let tool = Tool {
            name: "mytool",
            version: "1.0",
            url: file_url(&zip_path),
            sha256: sha,
            file: "mytool",
            whole: false,
        };
        let exe = store.tool(&tool).unwrap();
        assert_eq!(exe, store.tool_path(&tool));
        assert_eq!(fs::read(&exe).unwrap(), b"#!/bin/sh\necho hi\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&exe).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
        // Second time: no download (the archive is gone).
        fs::remove_file(&zip_path).unwrap();
        assert_eq!(store.tool(&tool).unwrap(), exe);

        // A wrong checksum is refused and nothing is installed.
        fs::write(&zip_path, make_zip(&[("mytool", b"x")], 0)).unwrap();
        let bad = Tool {
            version: "2.0",
            ..tool
        };
        let err = store.tool(&bad).unwrap_err().to_string();
        assert!(err.contains("checksum mismatch"), "{err}");
        assert!(!store.tool_path(&bad).exists());
    }

    #[test]
    fn downloads_a_whole_archive_tool() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("cm.zip");
        fs::write(
            &zip_path,
            make_zip(
                &[
                    ("cm-1/bin/cm.exe", b"exe".as_slice()),
                    ("cm-1/share/module.cmake", b"# module".as_slice()),
                ],
                8,
            ),
        )
        .unwrap();
        let sha = Box::leak(sha256_file(&zip_path).unwrap().into_boxed_str());
        let store = Store::new(tmp.path().join("home"));
        let tool = Tool {
            name: "cm",
            version: "1",
            url: file_url(&zip_path),
            sha256: sha,
            file: "cm-1/bin/cm.exe",
            whole: true,
        };
        let exe = store.tool(&tool).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"exe");
        let share = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("share/module.cmake");
        assert!(share.is_file(), "the rest of the archive is kept");
        assert!(cmake3("linux", "x86_64").is_some_and(|t| t.whole));
        assert!(cmake3("freebsd", "x86_64").is_none());
    }
}
