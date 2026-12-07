use anyhow::{Context, Result, bail};
use cxpm_manifest::{Backend, Manifest};
use std::io::{self, BufRead, Write};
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
    let mut manifest = Manifest::new_bin(&name)
        .with_context(|| format!("`{name}` is not a valid package name; pass --name"))?;

    let use_cmake = dir.join("CMakeLists.txt").is_file() && {
        eprintln!("Found a CMakeLists.txt in {}.", dir.display());
        ask(
            "Use it to build this project? [Y/n] ",
            &mut io::stdin().lock(),
        )?
    };
    if use_cmake {
        manifest.build.backend = Backend::Cmake;
    }

    fs::write(&manifest_path, manifest.to_toml())?;
    if !use_cmake {
        write_if_missing(&dir.join("src/main.cpp"), MAIN_CPP)?;
    }
    write_if_missing(&dir.join(".gitignore"), GITIGNORE)?;

    eprintln!("Created `{name}` in {}", dir.display());
    if use_cmake {
        eprintln!("  cxpm builds it with your CMakeLists.txt (backend = \"cmake\")");
    }
    eprintln!("  cxpm run    build and run it");
    Ok(())
}

/// Ask a yes/no question on stderr; Enter means yes. With no input at all
/// (a script, a closed stdin) the answer is also yes, so init never hangs.
fn ask(question: &str, input: &mut impl BufRead) -> Result<bool> {
    loop {
        eprint!("{question}");
        io::stderr().flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            eprintln!();
            return Ok(true);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "" | "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => eprintln!("  Please answer y or n."),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::ask;

    #[test]
    fn answers() {
        let yes = |text: &str| ask("?", &mut text.as_bytes()).unwrap();
        assert!(yes("\n"));
        assert!(yes("Y\n"));
        assert!(yes(" yes \n"));
        assert!(yes("")); // no input
        assert!(!yes("n\n"));
        assert!(!yes("No\r\n"));
        assert!(!yes("maybe\nn\n")); // asks again
    }
}
