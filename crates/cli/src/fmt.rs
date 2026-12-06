//! `cxpm fmt`: format the project's C++ files with clang-format.
//!
//! Uses the project's `.clang-format` if it has one (clang-format's default
//! style otherwise). Skips `build/`, `target/` and hidden directories.

use crate::project::{BuildOpts, Project};
use anyhow::{Context, Result, anyhow, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const EXTENSIONS: &[&str] = &[
    "c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "ipp", "inl",
];
const SKIP_DIRS: &[&str] = &["build", "target"];

pub fn fmt(check: bool) -> Result<()> {
    let root = Project::load(&BuildOpts::default(), vec![])?.root;
    let files = cpp_files(&root)?;
    if files.is_empty() {
        bail!("no C++ files found in {}", root.display());
    }

    let mut cmd = Command::new("clang-format");
    if check {
        cmd.args(["--dry-run", "--Werror"]);
    } else {
        cmd.arg("-i");
    }
    let before: Vec<Vec<u8>> = files
        .iter()
        .map(|f| fs::read(f).unwrap_or_default())
        .collect();
    let status = cmd
        .args(&files)
        .current_dir(&root)
        .status()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => anyhow!(
                "`clang-format` was not found on PATH. Install it (e.g. `sudo pacman -S clang`, \
                 `sudo apt install clang-format`, `brew install clang-format`)"
            ),
            _ => anyhow::Error::new(e).context("running clang-format"),
        })?;

    if check {
        if !status.success() {
            bail!("some files are not formatted; run `cxpm fmt` to fix them");
        }
        eprintln!("  {} files are formatted", files.len());
        return Ok(());
    }
    if !status.success() {
        bail!("clang-format failed");
    }
    let changed = files
        .iter()
        .zip(before)
        .filter(|(f, old)| fs::read(f).is_ok_and(|new| &new != old))
        .count();
    eprintln!("  Formatted {changed} of {} files", files.len());
    Ok(())
}

/// C++ files under `root`, relative to it, sorted.
fn cpp_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_ref()) {
                walk(root, &path, out)?;
            }
        } else if path
            .extension()
            .is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().as_ref()))
        {
            out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cpp_files;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn finds_cpp_files_and_skips_build_and_hidden_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        for f in [
            "src/a.cpp",
            "include/x/b.hpp",
            "build/gen.cpp",
            ".cache/c.cpp",
            "notes.txt",
            "tests/t.cc",
        ] {
            let p = tmp.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "").unwrap();
        }
        let files = cpp_files(tmp.path()).unwrap();
        let expected: Vec<PathBuf> = ["include/x/b.hpp", "src/a.cpp", "tests/t.cc"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(files, expected);
    }
}
