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
    Manifest::new_bin(&name)
        .with_context(|| format!("`{name}` is not a valid package name; pass --name"))?;

    let use_cmake = dir.join("CMakeLists.txt").is_file() && {
        eprintln!("Found a CMakeLists.txt in {}.", dir.display());
        ask(
            "Use it to build this project? [Y/n] ",
            &mut io::stdin().lock(),
        )?
    };
    let backend = if use_cmake {
        Backend::Cmake
    } else {
        Backend::Native
    };

    fs::write(&manifest_path, manifest_text(&name, backend))?;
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

/// The new `cxpm.toml`: every setting written out, with a comment saying what
/// it does, so a newcomer can read the file instead of the docs.
fn manifest_text(name: &str, backend: Backend) -> String {
    let (value, comment) = match backend {
        Backend::Cmake => ("cmake", "build with your CMakeLists.txt"),
        Backend::Native => (
            "native",
            "cxpm builds src/**/*.cpp itself (no CMake needed)",
        ),
    };
    let std = format!("std = \"{}\"", cxpm_manifest::DEFAULT_STD);
    // Only the native backend adds sanitizers; CMake projects set their own flags.
    let sanitize = match backend {
        Backend::Native => format!(
            "{:<22}# debug builds catch memory bugs (AddressSanitizer, UBSan)\n",
            "sanitize = true"
        ),
        Backend::Cmake => String::new(),
    };
    let backend = format!("backend = \"{value}\"");
    format!(
        "[package]\n\
         name = \"{name}\"\n\
         version = \"0.1.0\"\n\
         {std:<22}# C++ standard: c++17, c++20, c++23, ...\n\
         \n\
         [build]\n\
         {backend:<22}# {comment}\n\
         {sanitize}\
         \n\
         # Libraries: `cxpm add fmt` writes them here. See `cxpm search`.\n\
         [dependencies]\n"
    )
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
    use super::{ask, manifest_text};
    use cxpm_manifest::{Backend, Manifest};

    #[test]
    fn new_manifests_are_explicit_and_valid() {
        for backend in [Backend::Native, Backend::Cmake] {
            let text = manifest_text("hello", backend);
            let m: Manifest = text.parse().unwrap();
            assert_eq!(m.package.name, "hello");
            assert_eq!(m.build.backend, backend);
            insta::assert_snapshot!(format!("{backend:?}"), text);
        }
    }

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
