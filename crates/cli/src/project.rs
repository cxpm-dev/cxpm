//! Finding and loading the project, and turning CLI flags into a BuildConfig.

use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use cxpm_build::{BuildConfig, Link, Profile};
use cxpm_manifest::{Backend, Manifest};
use std::path::{Path, PathBuf};
use std::{env, fs};

#[derive(Args, Default)]
pub struct BuildOpts {
    /// Optimized build without debug info
    #[arg(long)]
    pub release: bool,
    /// Link statically
    #[arg(long = "static")]
    pub static_link: bool,
    /// Enable link-time optimization
    #[arg(long)]
    pub lto: bool,
    /// Override the backend from cxpm.toml
    #[arg(long, value_enum)]
    pub backend: Option<BackendArg>,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum BackendArg {
    Cmake,
    Native,
}

pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub backend: Backend,
    pub cfg: BuildConfig,
    /// C++ compiler: `$CXX`, or `c++`.
    pub cxx: String,
    /// C compiler for `.c` sources: `$CC`, or the one that goes with `cxx`.
    pub cc: String,
    /// `cxpm run file.cpp`: the one file this hidden project builds.
    pub script: Option<PathBuf>,
}

impl Project {
    pub fn load(opts: &BuildOpts, extra_args: Vec<String>) -> Result<Project> {
        let root = find_root(&env::current_dir()?)?;
        let path = root.join(cxpm_manifest::FILE_NAME);
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let manifest: Manifest = text.parse()?;
        Ok(Project::new(root, manifest, opts, extra_args))
    }

    pub fn new(
        root: PathBuf,
        manifest: Manifest,
        opts: &BuildOpts,
        extra_args: Vec<String>,
    ) -> Project {
        let backend = match opts.backend {
            Some(BackendArg::Cmake) => Backend::Cmake,
            Some(BackendArg::Native) => Backend::Native,
            None => manifest.build.backend,
        };
        let cxx = env::var("CXX").unwrap_or_else(|_| "c++".to_string());
        let mingw = cfg!(windows) && targets_mingw(&cxx);
        let cfg = BuildConfig {
            profile: if opts.release {
                Profile::Release
            } else {
                Profile::Debug
            },
            link: if opts.static_link {
                Link::Static
            } else {
                Link::Dynamic
            },
            lto: opts.lto,
            std: manifest.package.std.clone(),
            // MinGW's gcc ships no sanitizer runtimes.
            sanitize: manifest.build.sanitize && !mingw,
            extra_args,
            mingw,
        };
        Project {
            root,
            manifest,
            backend,
            cfg,
            cc: env::var("CC").unwrap_or_else(|_| cxpm_build::c_compiler(&cxx)),
            cxx,
            script: None,
        }
    }

    /// Recipe settings that apply here: the OS, plus on Windows `mingw` or
    /// `msvc` (clang with the Visual Studio libraries).
    pub fn platforms(&self) -> Vec<&'static str> {
        let mut p = vec![env::consts::OS];
        if self.cfg.mingw {
            p.push("mingw");
        } else if cfg!(windows) {
            p.push("msvc");
        }
        p
    }

    pub fn build_dir(&self) -> PathBuf {
        self.root.join("build").join(self.cfg.profile.dir_name())
    }
}

/// Whether `cxx` builds for MinGW (`x86_64-w64-mingw32`, or clang's
/// `x86_64-w64-windows-gnu`) rather than the Visual Studio libraries
/// (`x86_64-pc-windows-msvc`). Asks the compiler: `-dumpmachine`.
pub fn targets_mingw(cxx: &str) -> bool {
    std::process::Command::new(cxx)
        .arg("-dumpmachine")
        .output()
        .ok()
        .is_some_and(|o| is_mingw_triple(&String::from_utf8_lossy(&o.stdout)))
}

/// Extra link arguments for MinGW's gcc: GCC 14+ keeps parts of the
/// standard library (std::print's terminal output) in `libstdc++exp`, which
/// isn't linked by default. Older MinGW doesn't have it, so ask first.
pub fn mingw_link_extras(cxx: &str) -> Vec<String> {
    let found = std::process::Command::new(cxx)
        .arg("-print-file-name=libstdc++exp.a")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        // Not found: gcc prints just the name back.
        .is_some_and(|p| p != "libstdc++exp.a" && std::path::Path::new(&p).is_file());
    if found {
        vec!["-lstdc++exp".into()]
    } else {
        vec![]
    }
}

/// The compiler to name in `compile_commands.json` for editors. clangd takes
/// the target from the compiler's name: for plain `g++` on Windows it assumes
/// Visual Studio's headers and can't find MinGW's (`<bits/stdc++.h>`), even
/// though the program builds. MinGW ships the same compiler under its target
/// name too (`x86_64-w64-mingw32-g++.exe`): `None` unless that's the case.
pub fn editor_compiler(compiler: &str) -> Option<String> {
    let path = if Path::new(compiler).is_absolute() {
        PathBuf::from(compiler)
    } else {
        cxpm_fetch::tools::find_on_path(compiler, &env::var_os("PATH")?)?
    };
    let out = std::process::Command::new(&path)
        .arg("-dumpmachine")
        .output()
        .ok()?;
    let triple = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !is_mingw_triple(&triple) {
        return None;
    }
    target_named(&path, &triple)
}

/// `dir/g++.exe` -> `dir/<triple>-g++.exe`, if that file exists.
fn target_named(compiler: &Path, triple: &str) -> Option<String> {
    let name = compiler.file_name()?.to_str()?;
    if triple.is_empty() || name.starts_with(triple) {
        return None;
    }
    let named = compiler.with_file_name(format!("{triple}-{name}"));
    named
        .is_file()
        .then(|| named.display().to_string().replace('\\', "/"))
}

pub fn is_mingw_triple(triple: &str) -> bool {
    let t = triple.trim();
    t.contains("mingw") || t.ends_with("windows-gnu")
}

pub fn find_root(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(cxpm_manifest::FILE_NAME).is_file())
        .map(Path::to_path_buf)
        .with_context(|| {
            format!(
                "could not find {} in {} or any parent directory (run `cxpm init`)",
                cxpm_manifest::FILE_NAME,
                start.display()
            )
        })
}

pub fn write_if_changed(path: &Path, contents: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{is_mingw_triple, target_named};

    #[test]
    fn recognizes_mingw_targets() {
        assert!(is_mingw_triple("x86_64-w64-mingw32\n"));
        assert!(is_mingw_triple("x86_64-w64-windows-gnu"));
        assert!(!is_mingw_triple("x86_64-pc-windows-msvc"));
        assert!(!is_mingw_triple("x86_64-pc-linux-gnu"));
    }

    #[test]
    fn editors_get_the_target_named_compiler() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path();
        for f in ["g++.exe", "x86_64-w64-mingw32-g++.exe", "gcc.exe"] {
            std::fs::write(bin.join(f), "").unwrap();
        }
        let named = target_named(&bin.join("g++.exe"), "x86_64-w64-mingw32").unwrap();
        assert!(named.ends_with("/x86_64-w64-mingw32-g++.exe"), "{named}");
        assert!(!named.contains('\\'), "{named}");
        // No such file next to it, or already the target name: leave it.
        assert_eq!(
            target_named(&bin.join("gcc.exe"), "x86_64-w64-mingw32"),
            None
        );
        let already = bin.join("x86_64-w64-mingw32-g++.exe");
        assert_eq!(target_named(&already, "x86_64-w64-mingw32"), None);
    }
}
