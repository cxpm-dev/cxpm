//! `--watch`: do something, then again whenever a source file changes.
//!
//! Polls file modification times (a few times a second) instead of using OS
//! file events: no dependency, same behavior everywhere, and cheap for the
//! size of a C++ project's source tree.

use anyhow::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, SystemTime};

const POLL: Duration = Duration::from_millis(300);

/// Files that can change what gets built. Not `cxpm.lock` or
/// `compile_commands.json`: cxpm writes those itself.
const EXTENSIONS: &[&str] = &[
    "c", "cc", "cpp", "cxx", "c++", "h", "hh", "hpp", "hxx", "h++", "ipp", "inl", "tpp", "cmake",
];
const NAMES: &[&str] = &["cxpm.toml", "CMakeLists.txt"];

/// A folder to watch; `recursive` also covers subfolders (except build output
/// and hidden ones).
pub struct Root {
    pub dir: PathBuf,
    pub recursive: bool,
}

type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

fn watched(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    NAMES.contains(&name)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn skipped_dir(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "build" | "build-cmake" | "target")
}

fn snapshot(roots: &[Root]) -> Snapshot {
    fn walk(dir: &Path, recursive: bool, out: &mut Snapshot) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                let name = entry.file_name();
                if recursive && !skipped_dir(&name.to_string_lossy()) {
                    walk(&path, true, out);
                }
            } else if watched(&path) {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                out.insert(path, (modified, meta.len()));
            }
        }
    }
    let mut out = Snapshot::new();
    for root in roots {
        walk(&root.dir, root.recursive, &mut out);
    }
    out
}

/// Run `step` now and after every change under `roots`, forever (until Ctrl+C).
/// `step` may start a program; it is stopped before the next run.
pub fn watch(roots: &[Root], mut step: impl FnMut() -> Result<Option<Child>>) -> Result<()> {
    loop {
        let before = snapshot(roots);
        let mut child = match step() {
            Ok(child) => child,
            Err(e) => {
                eprintln!("error: {e:#}");
                None
            }
        };
        if child.is_none() {
            eprintln!("  Watching for changes (Ctrl+C to stop)");
        }
        loop {
            sleep(POLL);
            if let Some(c) = &mut child
                && let Ok(Some(status)) = c.try_wait()
            {
                child = None;
                match status.code() {
                    Some(0) => eprintln!("  Program exited; watching for changes"),
                    Some(code) => {
                        eprintln!("  Program exited with code {code}; watching for changes")
                    }
                    None => eprintln!("  Program stopped; watching for changes"),
                }
            }
            if snapshot(roots) != before {
                break;
            }
        }
        if let Some(mut c) = child {
            let _ = c.kill();
            let _ = c.wait();
        }
        eprintln!("\n  Change detected; rebuilding\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_source_changes_but_not_build_output() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        for d in ["src/deep", "build/debug", ".git", "notes"] {
            fs::create_dir_all(p.join(d)).unwrap();
        }
        for f in [
            "cxpm.toml",
            "src/main.cpp",
            "src/deep/x.hpp",
            "build/debug/gen.cpp",
            ".git/x.h",
            "cxpm.lock",
            "compile_commands.json",
            "notes/todo.txt",
        ] {
            fs::write(p.join(f), "a").unwrap();
        }
        let roots = [Root {
            dir: p.to_path_buf(),
            recursive: true,
        }];
        let files: Vec<_> = snapshot(&roots)
            .into_keys()
            .map(|k| {
                k.strip_prefix(p)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(files, ["cxpm.toml", "src/deep/x.hpp", "src/main.cpp"]);

        let before = snapshot(&roots);
        fs::write(p.join("cxpm.lock"), "changed").unwrap();
        fs::write(p.join("build/debug/gen.cpp"), "changed").unwrap();
        assert_eq!(snapshot(&roots), before, "cxpm's own output is ignored");
        fs::write(p.join("src/deep/x.hpp"), "longer").unwrap();
        assert_ne!(snapshot(&roots), before);

        let flat = [Root {
            dir: p.to_path_buf(),
            recursive: false,
        }];
        assert_eq!(snapshot(&flat).len(), 1, "only cxpm.toml at the top level");
    }
}
