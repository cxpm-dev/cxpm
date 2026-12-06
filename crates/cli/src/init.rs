use anyhow::{Context, Result, bail};
use cxpm_manifest::Manifest;
use std::path::{Path, PathBuf};
use std::{env, fs};

pub fn init(path: Option<PathBuf>, name: Option<String>) -> Result<()> {
    let dir = match path {
        Some(p) => p,
        None => env::current_dir()?,
    };
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let dir = std::path::absolute(&dir)?;

    let manifest_path = dir.join(cxpm_manifest::FILE_NAME);
    if manifest_path.exists() {
        bail!("{} already exists", manifest_path.display());
    }

    let name = match name {
        Some(n) => n,
        None => dir
            .file_name()
            .and_then(|n| n.to_str())
            .context("cannot infer a package name from the directory; pass --name")?
            .to_string(),
    };
    let manifest = Manifest::new_bin(&name)
        .with_context(|| format!("`{name}` is not a valid package name; pass --name"))?;

    fs::write(&manifest_path, manifest.to_toml())?;
    write_if_missing(&dir.join("src/main.cpp"), MAIN_CPP)?;
    write_if_missing(&dir.join(".gitignore"), GITIGNORE)?;

    eprintln!("Created `{name}` in {}", dir.display());
    eprintln!("  cxpm run    build and run it");
    Ok(())
}

const MAIN_CPP: &str = r#"#include <iostream>

int main() {
    std::cout << "Hello from cxpm!\n";
}
"#;

const GITIGNORE: &str = "/build/\n/compile_commands.json\n";

fn write_if_missing(path: &Path, contents: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}
