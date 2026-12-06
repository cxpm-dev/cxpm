//! The `cxpm` command. Glue only: each command calls the modules in order.
//! The modules never call each other.

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use cxpm_build::{BuildConfig, Link, Plan, Profile, TargetKind, TargetSpec};
use cxpm_emit::CompileCommand;
use cxpm_manifest::{Backend, Manifest};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

#[derive(Parser)]
#[command(name = "cxpm", version, about = "A fast, all-in-one C++ toolchain")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new project in PATH (default: current directory)
    Init {
        path: Option<PathBuf>,
        /// Package name (default: directory name)
        #[arg(long)]
        name: Option<String>,
    },
    /// Build the project
    Build {
        #[command(flatten)]
        opts: BuildOpts,
        /// Extra arguments passed straight to the backend
        #[arg(last = true)]
        backend_args: Vec<String>,
    },
    /// Build, then run a binary target
    Run {
        /// Binary target to run (needed only when there is more than one)
        target: Option<String>,
        #[command(flatten)]
        opts: BuildOpts,
        /// Arguments passed to the program
        #[arg(last = true)]
        program_args: Vec<String>,
    },
}

#[derive(Args)]
struct BuildOpts {
    /// Optimized build without debug info
    #[arg(long)]
    release: bool,
    /// Link statically
    #[arg(long = "static")]
    static_link: bool,
    /// Enable link-time optimization
    #[arg(long)]
    lto: bool,
    /// Override the backend from cxpm.toml
    #[arg(long, value_enum)]
    backend: Option<BackendArg>,
}

#[derive(Clone, Copy, ValueEnum)]
enum BackendArg {
    Cmake,
    Native,
}

impl From<BackendArg> for Backend {
    fn from(b: BackendArg) -> Self {
        match b {
            BackendArg::Cmake => Backend::Cmake,
            BackendArg::Native => Backend::Native,
        }
    }
}

fn main() {
    if let Err(e) = run_cli(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run_cli(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Init { path, name } => init(path, name),
        Cmd::Build { opts, backend_args } => build(&opts, backend_args).map(|_| ()),
        Cmd::Run {
            target,
            opts,
            program_args,
        } => run(target, &opts, &program_args),
    }
}

// ---------------------------------------------------------------- init

fn init(path: Option<PathBuf>, name: Option<String>) -> Result<()> {
    let dir = match path {
        Some(p) => p,
        None => env::current_dir()?,
    };
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let dir = dir.canonicalize()?;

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

// ---------------------------------------------------------------- build

struct Built {
    root: PathBuf,
    plan: Plan,
}

fn build(opts: &BuildOpts, backend_args: Vec<String>) -> Result<Built> {
    let root = find_root(&env::current_dir()?)?;
    let manifest_path = root.join(cxpm_manifest::FILE_NAME);
    let text = fs::read_to_string(&manifest_path)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    let manifest: Manifest = text.parse()?;

    if !manifest.dependencies.is_empty() {
        bail!("[dependencies] are not supported yet (coming in Phase 1)");
    }

    let backend = opts
        .backend
        .map(Backend::from)
        .unwrap_or(manifest.build.backend);
    if backend == Backend::Cmake {
        bail!(
            "the cmake backend is not implemented yet (coming in Phase 1).\n\
             Set `backend = \"native\"` under [build] in cxpm.toml, or pass --backend native"
        );
    }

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
        extra_args: backend_args,
    };

    let specs: Vec<TargetSpec> = manifest
        .effective_targets()
        .into_iter()
        .map(|(name, t)| TargetSpec {
            name,
            kind: match t.kind {
                cxpm_manifest::TargetKind::Bin => TargetKind::Bin,
                cxpm_manifest::TargetKind::Lib => TargetKind::Lib,
            },
            sources: t.sources,
            include: t.include,
        })
        .collect();

    let cxx = env::var("CXX").unwrap_or_else(|_| "c++".to_string());
    let plan = cxpm_build::plan(&root, &specs, &cfg, &cxx)?;

    let ninja_file = plan.build_dir.join("build.ninja");
    write_if_changed(&root.join(&ninja_file), &cxpm_build::generate_ninja(&plan))?;

    let directory = root.display().to_string();
    let commands: Vec<CompileCommand> = plan
        .compile_invocations()
        .into_iter()
        .map(|i| CompileCommand {
            directory: directory.clone(),
            file: i.file.display().to_string(),
            arguments: i.arguments,
            output: i.output.display().to_string(),
        })
        .collect();
    write_if_changed(
        &root.join("compile_commands.json"),
        &cxpm_emit::compile_commands_json(&commands),
    )?;

    let status = Command::new("ninja")
        .arg("-C")
        .arg(&root)
        .arg("-f")
        .arg(&ninja_file)
        // Build progress goes to stderr so `cxpm run` stdout is only the program's.
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => anyhow::anyhow!(
                "`ninja` was not found on PATH. Install it (e.g. `sudo pacman -S ninja`, \
                 `sudo apt install ninja-build`, `brew install ninja`)"
            ),
            _ => anyhow::Error::new(e).context("running ninja"),
        })?;
    if !status.success() {
        bail!("build failed");
    }
    Ok(Built { root, plan })
}

fn find_root(start: &Path) -> Result<PathBuf> {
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

fn write_if_changed(path: &Path, contents: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}

// ---------------------------------------------------------------- run

fn run(target: Option<String>, opts: &BuildOpts, args: &[String]) -> Result<()> {
    let built = build(opts, Vec::new())?;
    let bins: Vec<_> = built
        .plan
        .targets
        .iter()
        .filter(|t| t.kind == TargetKind::Bin)
        .collect();

    let chosen = match target {
        Some(name) => bins.iter().find(|t| t.name == name).with_context(|| {
            format!(
                "no binary target named `{name}` (available: {})",
                names(&bins)
            )
        })?,
        None => match bins.as_slice() {
            [only] => only,
            [] => bail!("this package has no binary targets"),
            _ => bail!(
                "several binary targets; pick one: cxpm run <{}>",
                names(&bins)
            ),
        },
    };

    let status = Command::new(built.root.join(&chosen.output))
        .args(args)
        .status()
        .with_context(|| format!("running {}", chosen.output.display()))?;
    std::process::exit(status.code().unwrap_or(1));
}

fn names(bins: &[&cxpm_build::PlannedTarget]) -> String {
    bins.iter()
        .map(|t| t.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
