//! Compile every `registry/index/*.toml` into the binary as the built-in index.

use std::path::Path;
use std::{env, fs};

fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../registry/index");
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files: Vec<_> = fs::read_dir(&dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|e| e == "toml"));
    files.sort();

    let mut out = String::from("pub static BUILTIN: &[(&str, &str)] = &[\n");
    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
        let name = path.file_stem().unwrap().to_string_lossy();
        out.push_str(&format!("    ({name:?}, include_str!({:?})),\n", path));
    }
    out.push_str("];\n");
    out.push_str(&format!("pub const TIME: u64 = {};\n", index_time(&dir)));
    let headers = dir.join("headers.txt");
    println!("cargo:rerun-if-changed={}", headers.display());
    out.push_str(&format!(
        "pub static HEADERS: &str = include_str!({:?});\n",
        headers
    ));
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("builtin.rs"),
        out,
    )
    .unwrap();
}

/// When `registry/index` last changed in git (Unix seconds), so a downloaded
/// copy can be compared with this one; 0 outside a git checkout. A shallow
/// checkout may not have that commit: then HEAD's time (an upper bound).
fn index_time(dir: &Path) -> u64 {
    let git = |args: &[&str]| -> Option<u64> {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .ok()?;
        String::from_utf8(out.stdout).ok()?.trim().parse().ok()
    };
    git(&["log", "-1", "--format=%ct", "--", "."])
        .or_else(|| git(&["log", "-1", "--format=%ct"]))
        .unwrap_or(0)
}
