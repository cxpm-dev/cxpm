//! `cxpm run hello.cpp`: build and run a single C++ file, no project needed.
//!
//! Settings come from `// cxpm:` comment lines in the file:
//!
//! ```cpp
//! // cxpm: fmt spdlog@^1.14 std=c++23
//! ```
//!
//! Each word is a registry package (`name` or `name@version`) or `std=...`.
//! The build happens in a hidden project under `$CXPM_HOME/scripts/`; its
//! lockfile keeps versions stable between runs. The only file written next to
//! the script is a `compile_commands.json` for editors (see [`write_editor_db`]).

use crate::project::{BuildOpts, Project};
use anyhow::{Context, Result, bail};
use cxpm_build::{TargetKind, TargetSpec, cmake};
use cxpm_emit::CompileCommand;
use cxpm_fetch::Store;
use std::fs;
use std::path::{Component, Path, PathBuf};

const EXTENSIONS: &[&str] = &["cpp", "cc", "cxx", "c++"];

/// Whether `cxpm run <arg>` names a source file rather than a target.
pub fn is_script(arg: &str) -> bool {
    Path::new(arg)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// What the `// cxpm:` lines ask for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub std: Option<String>,
    /// (name, version requirement)
    pub deps: Vec<(String, String)>,
}

pub fn parse_header(source: &str) -> Result<Header> {
    let mut header = Header::default();
    for (n, line) in source.lines().enumerate() {
        let Some(rest) = line.trim_start().strip_prefix("// cxpm:") else {
            continue;
        };
        for word in rest.split_whitespace() {
            let bad = |why: &str| format!("line {}: `{word}` {why}", n + 1);
            if word.contains(['"', '\\']) || word.chars().any(char::is_control) {
                bail!(bad("has characters that aren't allowed"));
            }
            if let Some(std) = word.strip_prefix("std=") {
                header.std = Some(std.to_string());
                continue;
            }
            let (name, version) = word.split_once('@').unwrap_or((word, "*"));
            if !cxpm_manifest::is_valid_name(name) || version.is_empty() {
                bail!(bad(
                    "is not a package (use `name` or `name@version`, or `std=c++20`)"
                ));
            }
            header.deps.push((name.to_string(), version.to_string()));
        }
    }
    Ok(header)
}

/// The hidden project that builds `file`.
pub fn project(file: &str, opts: &BuildOpts) -> Result<Project> {
    let file = normalize(&std::path::absolute(file)?);
    let source =
        fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let header = parse_header(&source).with_context(|| format!("in {}", file.display()))?;

    let name = program_name(&file);
    let mut toml = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nstd = \"{}\"\n\n\
         [build]\nbackend = \"native\"\n\n[dependencies]\n",
        header.std.as_deref().unwrap_or(cxpm_manifest::DEFAULT_STD)
    );
    for (dep, version) in &header.deps {
        toml.push_str(&format!("{dep} = \"{version}\"\n"));
    }
    let manifest = toml
        .parse()
        .with_context(|| format!("in the `// cxpm:` lines of {}", file.display()))?;

    let key = cmake::build_key(&[&file.to_string_lossy()]);
    let root = Store::default_root()?
        .join("scripts")
        .join(format!("{name}-{key}"));
    fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
    // For anyone who looks: what this hidden project builds.
    fs::write(root.join("cxpm.toml"), &toml)?;

    let mut project = Project::new(root, manifest, opts, Vec::new());
    project.script = Some(file);
    Ok(project)
}

/// The one target of a script project: the file, compiled where it is.
pub fn target(project: &Project, file: &Path) -> TargetSpec {
    TargetSpec {
        name: project.manifest.package.name.clone(),
        kind: TargetKind::Bin,
        root: file.parent().map(Path::to_path_buf).unwrap_or_default(),
        package: None,
        sources: vec![glob_escape(
            &file.file_name().unwrap_or_default().to_string_lossy(),
        )],
        include: vec![],
    }
}

/// Write `compile_commands.json` next to the script so editors (clangd) find
/// its libraries. Several scripts in one folder share the file. Never touches
/// a database another tool wrote, and writes nothing when a parent folder has
/// one (ours would hide it from the editor). Failures only warn: the program
/// still runs.
pub fn write_editor_db(file: &Path, hidden_root: &Path, commands: &[CompileCommand]) {
    let Some(dir) = file.parent() else { return };
    let scripts = hidden_root.parent().unwrap_or(hidden_root);
    let path = dir.join("compile_commands.json");
    let Some(existing) = editor_db_owner_check(dir, scripts) else {
        return;
    };
    let text = merge_editor_db(existing, file, commands);
    if let Err(e) = crate::project::write_if_changed(&path, &text) {
        eprintln!("  warning: could not write {} ({e})", path.display());
    }
}

/// `None` if another tool's database is in `dir` or a parent (`x/` or
/// `x/build/`); otherwise our entries already in `dir`'s database.
fn editor_db_owner_check(dir: &Path, scripts: &Path) -> Option<Vec<CompileCommand>> {
    let ours = |text: &str| {
        cxpm_emit::parse_compile_commands(text).ok().filter(|db| {
            db.iter()
                .all(|c| Path::new(&c.directory).starts_with(scripts))
        })
    };
    let mut existing = Vec::new();
    for folder in dir.ancestors() {
        for candidate in [
            folder.join("compile_commands.json"),
            folder.join("build").join("compile_commands.json"),
        ] {
            let Ok(text) = fs::read_to_string(&candidate) else {
                continue;
            };
            let db = ours(&text)?;
            if candidate == dir.join("compile_commands.json") {
                existing = db;
            }
        }
    }
    Some(existing)
}

/// `existing` with `file`'s entries replaced by `commands`, sorted by file.
fn merge_editor_db(
    existing: Vec<CompileCommand>,
    file: &Path,
    commands: &[CompileCommand],
) -> String {
    let file = file.display().to_string();
    let mut all: Vec<CompileCommand> = existing.into_iter().filter(|c| c.file != file).collect();
    all.extend(commands.iter().cloned());
    all.sort_by(|a, b| a.file.cmp(&b.file));
    cxpm_emit::compile_commands_json(&all)
}

/// The program's name: the file name without extension, made a valid package name.
fn program_name(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let name: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cxpm_manifest::is_valid_name(&name) {
        name
    } else {
        "script".into()
    }
}

/// `path` without `.` and `..` parts, so `x.cpp` and `sub/../x.cpp` are the
/// same script. (Not `canonicalize`: that gives `\\?\` paths on Windows.)
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `name` as a glob pattern that matches only itself.
fn glob_escape(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '[' | ']' | '*' | '?' => format!("[{c}]"),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_source_files() {
        assert!(is_script("hello.cpp"));
        assert!(is_script("dir/x.CC"));
        assert!(is_script("a.cxx"));
        assert!(!is_script("hello"));
        assert!(!is_script("calc"));
        assert!(!is_script("x.h"));
    }

    #[test]
    fn reads_cxpm_comment_lines() {
        let h = parse_header(
            "// cxpm: fmt spdlog@^1.14\n#include <x>\n  // cxpm: std=c++23\n// other\n",
        )
        .unwrap();
        assert_eq!(h.std.as_deref(), Some("c++23"));
        assert_eq!(
            h.deps,
            [
                ("fmt".to_string(), "*".to_string()),
                ("spdlog".to_string(), "^1.14".to_string())
            ]
        );
        assert_eq!(parse_header("int main() {}").unwrap(), Header::default());
    }

    #[test]
    fn rejects_bad_words() {
        for bad in ["// cxpm: fm/t", "// cxpm: fmt@", "// cxpm: a\"b"] {
            let err = parse_header(bad).unwrap_err().to_string();
            assert!(err.starts_with("line 1: "), "{err}");
        }
    }

    #[test]
    fn normalizes_dots() {
        let base = std::path::absolute("x").unwrap();
        let dir = base.parent().unwrap();
        assert_eq!(normalize(&dir.join("a/../b/./c.cpp")), dir.join("b/c.cpp"));
    }

    #[test]
    fn names_and_patterns() {
        assert_eq!(program_name(Path::new("/x/hello world.cpp")), "hello_world");
        assert_eq!(glob_escape("a[1]*.cpp"), "a[[]1[]][*].cpp");
    }
}
