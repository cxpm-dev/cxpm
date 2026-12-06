//! The `cxpm` command. Glue only: each command calls the library crates in
//! order. The library crates never call each other.

mod add;
mod build;
mod deps;
mod init;
mod project;

use anyhow::Result;
use clap::{Parser, Subcommand};
use project::BuildOpts;
use std::path::PathBuf;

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
    /// Fetch and build dependencies, then build the project
    Build {
        #[command(flatten)]
        opts: BuildOpts,
        /// Extra arguments passed straight to the backend
        #[arg(last = true)]
        backend_args: Vec<String>,
    },
    /// Build, then run a binary target
    Run {
        /// Binary target to run (default: the one named like the package, or the only one)
        target: Option<String>,
        #[command(flatten)]
        opts: BuildOpts,
        /// Arguments passed to the program
        #[arg(last = true)]
        program_args: Vec<String>,
    },
    /// Fetch and build dependencies only, using cxpm.lock when present
    Install {
        #[command(flatten)]
        opts: BuildOpts,
    },
    /// Like install, but ignore cxpm.lock and re-resolve every dependency
    Update {
        #[command(flatten)]
        opts: BuildOpts,
    },
    /// Add dependencies to cxpm.toml and install them
    Add(add::AddArgs),
    /// Remove dependencies from cxpm.toml
    #[command(alias = "rm")]
    Remove {
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// List registry packages, optionally matching a term
    Search { term: Option<String> },
}

fn main() {
    if let Err(e) = run_cli(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run_cli(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Init { path, name } => init::init(path, name),
        Cmd::Build { opts, backend_args } => build::build(&opts, backend_args).map(|_| ()),
        Cmd::Run {
            target,
            opts,
            program_args,
        } => build::run(target, &opts, &program_args),
        Cmd::Install { opts } => build::install(&opts, false),
        Cmd::Update { opts } => build::install(&opts, true),
        Cmd::Add(args) => add::add(args),
        Cmd::Remove { names } => add::remove(names),
        Cmd::Search { term } => add::search(term),
    }
}
