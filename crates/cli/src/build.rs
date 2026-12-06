//! `cxpm build` / `cxpm run`: install dependencies, then build with the
//! chosen backend.

use crate::deps::{self, Deps};
use crate::project::{BuildOpts, Project, write_if_changed};
use anyhow::{Context, Result, anyhow, bail};
use cxpm_build::{TargetKind, TargetSpec, cmake};
use cxpm_emit::CompileCommand;
use cxpm_manifest::Backend;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Built {
    pub package: String,
    /// Runnable binaries: (name, absolute path).
    pub bins: Vec<(String, PathBuf)>,
}

pub fn build(opts: &BuildOpts, backend_args: Vec<String>) -> Result<Built> {
    let project = Project::load(opts, backend_args)?;
    let deps = deps::install(&project, false)?;
    let bins = match project.backend {
        Backend::Native => build_native(&project, deps)?,
        Backend::Cmake => build_cmake(&project, &deps)?,
    };
    Ok(Built {
        package: project.manifest.package.name.clone(),
        bins,
    })
}

fn build_native(project: &Project, deps: Deps) -> Result<Vec<(String, PathBuf)>> {
    let root = &project.root;
    let mut specs: Vec<TargetSpec> = project
        .manifest
        .effective_targets()
        .into_iter()
        .map(|(name, t)| TargetSpec {
            name,
            kind: match t.kind {
                cxpm_manifest::TargetKind::Bin => TargetKind::Bin,
                cxpm_manifest::TargetKind::Lib => TargetKind::Lib,
            },
            root: PathBuf::new(),
            package: None,
            sources: t.sources,
            include: t.include,
        })
        .collect();
    specs.extend(deps.native);

    let plan = cxpm_build::plan(root, &specs, &deps.prebuilt, &project.cfg, &project.cxx)?;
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
        .arg(root)
        .arg("-f")
        .arg(&ninja_file)
        // Build progress goes to stderr so `cxpm run` stdout is only the program's.
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => anyhow!(
                "`ninja` was not found on PATH. Install it (e.g. `sudo pacman -S ninja`, \
                 `sudo apt install ninja-build`, `brew install ninja`)"
            ),
            _ => anyhow::Error::new(e).context("running ninja"),
        })?;
    if !status.success() {
        bail!("build failed");
    }
    Ok(plan
        .targets
        .iter()
        .filter(|t| t.kind == TargetKind::Bin)
        .map(|t| (t.name.clone(), root.join(&t.output)))
        .collect())
}

fn build_cmake(project: &Project, deps: &Deps) -> Result<Vec<(String, PathBuf)>> {
    let root = &project.root;
    if !root.join("CMakeLists.txt").is_file() {
        bail!(
            "the cmake backend needs a CMakeLists.txt in {}.\n\
             For a cxpm-only project, set `backend = \"native\"` under [build] in cxpm.toml",
            root.display()
        );
    }
    if !deps.non_cmake.is_empty() {
        bail!(
            "the cmake backend can only use CMake-based dependencies for now; \
             these are not: {}",
            deps.non_cmake.join(", ")
        );
    }
    let build_dir = project.build_dir();
    let args = cmake::configure_args(
        &project.cfg,
        cmake::Role::Project,
        &deps.cmake_prefixes,
        None,
    );
    cmake::build(root, &build_dir, &args, false, false).map_err(|e| anyhow!("{e}"))?;

    let db = build_dir.join("compile_commands.json");
    if let Ok(text) = fs::read_to_string(&db) {
        write_if_changed(&root.join("compile_commands.json"), &text)?;
    }
    executables(&build_dir)
}

/// Executables CMake produced, found by walking the build dir.
fn executables(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    use std::os::unix::fs::PermissionsExt;
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if path.is_dir() {
            if name != "CMakeFiles" {
                found.extend(executables(&path)?);
            }
        } else if fs::metadata(&path)?.permissions().mode() & 0o111 != 0 {
            found.push((name, path));
        }
    }
    found.sort();
    Ok(found)
}

pub fn run(target: Option<String>, opts: &BuildOpts, args: &[String]) -> Result<()> {
    let built = build(opts, Vec::new())?;
    let names = || {
        built
            .bins
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let find = |name: &str| built.bins.iter().find(|(n, _)| n == name);

    let (_, path) = match &target {
        Some(name) => find(name)
            .with_context(|| format!("no binary target named `{name}` (available: {})", names()))?,
        None => match (find(&built.package), built.bins.as_slice()) {
            (Some(bin), _) => bin,
            (None, [only]) => only,
            (None, []) => bail!("this package has no binary targets"),
            (None, _) => bail!("several binary targets; pick one: cxpm run <{}>", names()),
        },
    };

    let status = Command::new(path)
        .args(args)
        .status()
        .with_context(|| format!("running {}", path.display()))?;
    std::process::exit(status.code().unwrap_or(1));
}

pub fn install(opts: &BuildOpts, update: bool) -> Result<()> {
    let project = Project::load(opts, Vec::new())?;
    deps::install(&project, update)?;
    let n = project.manifest.dependencies.len();
    eprintln!(
        "  {n} direct dependenc{} ready",
        if n == 1 { "y" } else { "ies" }
    );
    Ok(())
}
