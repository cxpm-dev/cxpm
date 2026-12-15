//! The `cxpm` command. Glue only: each command calls the library crates in
//! order. The library crates never call each other.

mod add;
mod build;
mod deps;
mod doctor;
mod existing;
mod export;
mod fmt;
mod gitignore;
mod index;
mod init;
mod links;
mod ninja;
mod own_build;
mod packages;
mod project;
mod script;
mod system;
mod templates;
mod vscode;
mod watch;
mod wintools;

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
        /// Start from a template
        #[arg(long, short, value_enum)]
        template: Option<templates::Template>,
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
        /// Binary target to run (default: the one named like the package, or the
        /// only one), or a single .cpp file to build and run without a project
        target: Option<String>,
        #[command(flatten)]
        opts: BuildOpts,
        /// Rebuild and restart the program whenever a source file changes
        #[arg(long, short)]
        watch: bool,
        /// Arguments passed to the program
        #[arg(last = true)]
        program_args: Vec<String>,
    },
    /// Build and run the tests (tests/*.cpp, or targets with type = "test")
    Test {
        /// Only run tests whose name contains this
        filter: Option<String>,
        #[command(flatten)]
        opts: BuildOpts,
        /// Show the output of passing tests too
        #[arg(long, short)]
        verbose: bool,
        /// Run the tests again whenever a source file changes
        #[arg(long, short)]
        watch: bool,
        /// Arguments passed to every test program
        #[arg(last = true)]
        test_args: Vec<String>,
    },
    /// Write a build file for another tool from cxpm.toml
    Export {
        #[command(subcommand)]
        format: ExportFormat,
    },
    /// Format C++ files with clang-format
    Fmt {
        /// Don't change files; fail if any need formatting (for CI)
        #[arg(long)]
        check: bool,
    },
    /// Create .gitignore, or add to it, the files cxpm generates (build/, ...)
    Gitignore,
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
    Search {
        term: Option<String>,
        /// Print JSON (name, version, description, homepage) for scripts
        #[arg(long)]
        json: bool,
    },
    /// Check that the tools cxpm uses are installed, and how to install what's missing
    Doctor {
        /// Print JSON on stdout for scripts
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ExportFormat {
    /// CMakeLists.txt, buildable with plain CMake
    Cmake {
        /// Overwrite an existing CMakeLists.txt
        #[arg(long)]
        force: bool,
    },
}

fn main() {
    default_compilers();
    if let Err(e) = run_cli(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

/// Windows has no `c++`/`cc`: use LLVM's clang (with the Visual Studio
/// libraries) when it's installed, otherwise MinGW's gcc. Export the choice so
/// CMake builds of dependencies use the same compilers.
fn default_compilers() {
    if cfg!(windows) && std::env::var_os("CXX").is_none() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let have = |name: &str| cxpm_fetch::tools::find_on_path(name, &path).is_some();
        let (cxx, cc) = wintools::pick_compilers(
            have("clang++"),
            have("g++"),
            wintools::visual_studio_installed(),
            || project::targets_mingw("clang++"),
        );
        // SAFETY: called first thing in main, before any other thread exists.
        unsafe {
            std::env::set_var("CXX", cxx);
            if std::env::var_os("CC").is_none() {
                std::env::set_var("CC", cc);
            }
        }
    }
    // clang with Visual Studio's C++ library: that library needs C++14 or
    // newer, so code asking for C++11 (`-std=c++11` in old CMakeLists) gets
    // C++14 there, as it builds with MinGW and elsewhere.
    if cfg!(windows) && std::env::var_os("CCC_OVERRIDE_OPTIONS").is_none() {
        let cxx = std::env::var("CXX").unwrap_or_default();
        if cxx.contains("clang") && !project::targets_mingw(&cxx) {
            // SAFETY: as above, still before any other thread exists.
            unsafe {
                std::env::set_var(
                    "CCC_OVERRIDE_OPTIONS",
                    // Regular expressions (`+` escaped); `#` keeps clang quiet.
                    r"# s/^-std=c\+\+11$/-std=c++14/ s/^-std=gnu\+\+11$/-std=gnu++14/",
                );
            }
        }
    }
}

fn run_cli(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Init {
            path,
            name,
            template,
        } => init::init(path, name, template),
        Cmd::Build { opts, backend_args } => build::build(&opts, backend_args).map(|_| ()),
        Cmd::Run {
            target,
            opts,
            watch,
            program_args,
        } => build::run(target, &opts, &program_args, watch),
        Cmd::Test {
            filter,
            opts,
            verbose,
            watch: true,
            test_args,
        } => build::test_watch(filter, &opts, verbose, &test_args),
        Cmd::Test {
            filter,
            opts,
            verbose,
            watch: false,
            test_args,
        } => build::test(filter, &opts, verbose, &test_args),
        Cmd::Fmt { check } => fmt::fmt(check),
        Cmd::Export {
            format: ExportFormat::Cmake { force },
        } => export::export_cmake(force),
        Cmd::Gitignore => gitignore::gitignore(),
        Cmd::Install { opts } => build::install(&opts, false),
        Cmd::Update { opts } => build::install(&opts, true),
        Cmd::Add(args) => add::add(args),
        Cmd::Remove { names } => add::remove(names),
        Cmd::Search { term, json } => add::search(term, json),
        Cmd::Doctor { json } => doctor::doctor(json),
    }
}
