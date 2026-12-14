use crate::templates::{self, Template};
use anyhow::{Context, Result, bail};
use cxpm_manifest::{Backend, Manifest};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::{env, fs};

pub fn init(path: Option<PathBuf>, name: Option<String>, template: Option<Template>) -> Result<()> {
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
        // The folder's name, with spaces and the like turned into `-`.
        None => crate::existing::package_name(&dir),
    };
    Manifest::new_bin(&name)
        .with_context(|| format!("`{name}` is not a valid package name; pass --name"))?;

    // Asking for a template means a new cxpm project, whatever is already there.
    let use_cmake = template.is_none() && dir.join("CMakeLists.txt").is_file() && {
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

    // Code already here, without a build file: build it as it is.
    let mut existing = match (&template, use_cmake) {
        (None, false) => {
            let cxx = env::var("CXX").unwrap_or_else(|_| "c++".to_string());
            crate::existing::detect(&dir, crate::existing::Toolchain::current(&cxx))
        }
        _ => None,
    };

    let template = template.unwrap_or_default();
    let rendered = templates::render(template, &name);
    let mut text = manifest_text(&name, backend);
    let mut libraries = Vec::new();
    if let Some(found) = existing.as_mut() {
        // Libraries its #includes name (`raylib.h` -> raylib), and on
        // Windows the system libraries (`winsock2.h` -> ws2_32).
        let registry = crate::deps::registry(crate::deps::Refresh::IfOld)?;
        crate::existing::drop_headers_without_libraries(&dir, found, |i| {
            registry.package_for_include(i).is_some()
        });
        let all = crate::existing::external_includes(&dir, found);
        let cxx = env::var("CXX").unwrap_or_else(|_| "c++".to_string());
        let toolchain = crate::existing::Toolchain::current(&cxx);
        let (includes, system_includes) = crate::existing::split_system_first(&all, |h| {
            crate::existing::system_has(&registry, &cxx, toolchain, h)
        });
        libraries = crate::existing::libraries(&registry, &includes);
        crate::existing::older_versions_for_code(&dir, &registry, &mut libraries);
        // After the libraries: the folders it adds may hold copies of their headers.
        crate::existing::add_include_roots(&dir, found, |i| {
            registry.package_for_include(i).is_some()
        });
        let system = if cfg!(windows) {
            crate::links::windows_libs_for(&system_includes)
        } else if cfg!(target_os = "linux") {
            crate::links::linux_libs_for(&system_includes)
        } else {
            Vec::new()
        };
        for lib in system {
            if !found.link.contains(&lib) {
                found.link.push(lib);
            }
        }
        for (lib, version) in &libraries {
            text.push_str(&format!("{lib} = \"{version}\"\n"));
        }
        text.push_str(&targets_text(&name, found));
    } else if use_cmake {
        // Libraries its find_package calls name (`find_package(SDL3)`).
        let registry = crate::deps::registry(crate::deps::Refresh::IfOld)?;
        let names = crate::existing::cmake_find_packages(&dir);
        let (found, _) = crate::existing::cmake_libraries(&registry, &names);
        for (lib, version) in &found {
            text.push_str(&format!("{lib} = \"{version}\"\n"));
        }
        libraries = found;
    } else {
        text = with_template(text, &rendered)?;
    }
    // Never write a cxpm.toml that cxpm itself would reject.
    text.parse::<Manifest>()
        .context("internal error: the generated cxpm.toml is invalid")?;

    fs::write(&manifest_path, text)?;
    if !use_cmake && existing.is_none() {
        for (path, contents) in &rendered.files {
            write_if_missing(&dir.join(path), contents)?;
        }
    }
    write_if_missing(&dir.join(".gitignore"), GITIGNORE)?;

    eprintln!("Created `{name}` in {}", dir.display());
    if use_cmake {
        eprintln!("  cxpm builds it with your CMakeLists.txt (backend = \"cmake\")");
        if !libraries.is_empty() {
            let list: Vec<String> = libraries.iter().map(|(n, v)| format!("{n} {v}")).collect();
            eprintln!("  libraries  {} (from find_package)", list.join(", "));
        }
        eprintln!("  cxpm run    build and run it");
        return Ok(());
    }
    if let Some(found) = &existing {
        eprintln!("  Found your code (see [targets] in cxpm.toml):");
        if found.programs.is_empty() {
            eprintln!("    sources  {}", found.sources.join(", "));
        } else {
            let names: Vec<&str> = found.programs.iter().map(|p| p.name.as_str()).collect();
            eprintln!(
                "    programs {} (one per file with a main)",
                names.join(", ")
            );
        }
        if !found.include.is_empty() {
            eprintln!("    include  {}", found.include.join(", "));
        }
        if !found.link.is_empty() {
            eprintln!("    link     {}", found.link.join(", "));
        }
        if !libraries.is_empty() {
            let list: Vec<String> = libraries.iter().map(|(n, v)| format!("{n} {v}")).collect();
            eprintln!("    libraries  {} (from your #includes)", list.join(", "));
        }
        eprintln!("  cxpm run    build and run it");
        return Ok(());
    }
    let width = rendered
        .next
        .iter()
        .map(|(c, _)| c.len())
        .max()
        .unwrap_or(0);
    for (command, what) in &rendered.next {
        eprintln!("  {command:<width$}   {what}");
    }
    Ok(())
}

/// `[targets.<name>]` for code `cxpm init` found.
fn targets_text(name: &str, found: &crate::existing::Existing) -> String {
    let list = |items: &[String]| -> String {
        let quoted: Vec<String> = items.iter().map(|i| format!("{i:?}")).collect();
        format!("[{}]", quoted.join(", "))
    };
    let mut s = String::from(
        "\n# Your code, as `cxpm init` found it. Edit the lists if something is missing.\n",
    );
    for (target, sources) in found.targets(name) {
        s.push_str(&format!(
            "[targets.{target}]\ntype = \"bin\"\nsources = {}\n",
            list(&sources)
        ));
        if !found.include.is_empty() {
            s.push_str(&format!(
                "include = {}      # header folders (-I)\n",
                list(&found.include)
            ));
        }
        if !found.link.is_empty() || cfg!(windows) {
            s.push_str(&format!(
                "link = {}      # prebuilt library files and system libraries (opengl32, gdi32, ...)\n",
                list(&found.link)
            ));
        }
        s.push('\n');
    }
    s
}

/// Add a template's libraries (newest registry versions, like `cxpm add`; they
/// download on the first build) and extra sections to the manifest text.
fn with_template(mut text: String, rendered: &templates::Rendered) -> Result<String> {
    let registry = crate::deps::registry(crate::deps::Refresh::IfOld)?;
    let version = |name: &str| -> Result<String> {
        registry
            .get(name)
            .and_then(|p| p.latest())
            .map(|v| v.to_string())
            .with_context(|| format!("the template needs `{name}`, which isn't in the registry"))
    };
    for dep in rendered.dependencies {
        text.push_str(&format!("{dep} = \"{}\"\n", version(dep)?));
    }
    if !rendered.dev_dependencies.is_empty() {
        text.push_str("\n# Only for tests (`cxpm add --dev`).\n[dev-dependencies]\n");
        for dep in rendered.dev_dependencies {
            text.push_str(&format!("{dep} = \"{}\"\n", version(dep)?));
        }
    }
    text.push_str(&rendered.manifest_extra);
    Ok(text)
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
