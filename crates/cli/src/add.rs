//! `cxpm add`, `cxpm remove` and `cxpm search`.

use crate::deps;
use crate::project::{BuildOpts, Project};
use anyhow::{Context, Result, bail};
use clap::Args;
use cxpm_manifest::{Dependency, DependencySource, GitRef, Section};
use cxpm_registry::Registry;
use semver::VersionReq;
use std::fs;
use std::path::Path;

#[derive(Args)]
pub struct AddArgs {
    /// Registry packages (`fmt`, `fmt@11`, `spdlog@^1.14`), or one name with
    /// --git, --path or --url
    #[arg(required = true)]
    packages: Vec<String>,
    /// Git repository URL
    #[arg(long, conflicts_with_all = ["path", "url"])]
    git: Option<String>,
    /// Git tag
    #[arg(long, requires = "git", conflicts_with_all = ["branch", "rev"])]
    tag: Option<String>,
    /// Git branch
    #[arg(long, requires = "git", conflicts_with = "rev")]
    branch: Option<String>,
    /// Git commit
    #[arg(long, requires = "git")]
    rev: Option<String>,
    /// Local directory
    #[arg(long, conflicts_with = "url")]
    path: Option<String>,
    /// Archive URL (.tar.gz, .tar.xz, .zip, ...)
    #[arg(long)]
    url: Option<String>,
    /// Archive checksum (cxpm prints it if you leave it out)
    #[arg(long, requires = "url")]
    sha256: Option<String>,
    /// Add to [dev-dependencies] (only for this project's tests)
    #[arg(long, short = 'D')]
    dev: bool,
    /// Extra CMake argument for this dependency (repeatable)
    #[arg(long = "cmake-arg", allow_hyphen_values = true)]
    cmake_args: Vec<String>,
}

pub fn add(args: AddArgs) -> Result<()> {
    let direct = match (&args.git, &args.path, &args.url) {
        (Some(git), _, _) => Some(DependencySource::Git {
            git: git.clone(),
            reference: match (&args.tag, &args.branch, &args.rev) {
                (Some(t), _, _) => GitRef::Tag(t.clone()),
                (_, Some(b), _) => GitRef::Branch(b.clone()),
                (_, _, Some(r)) => GitRef::Rev(r.clone()),
                _ => GitRef::DefaultBranch,
            },
        }),
        (_, Some(path), _) => Some(DependencySource::Path { path: path.clone() }),
        (_, _, Some(url)) => Some(DependencySource::Url {
            url: url.clone(),
            sha256: args.sha256.clone(),
        }),
        _ => None,
    };

    let mut added = Vec::new();
    match direct {
        Some(source) => {
            let [name] = args.packages.as_slice() else {
                bail!("--git, --path and --url take exactly one package name");
            };
            added.push((name.clone(), source, String::new()));
        }
        None => {
            let registry = deps::registry(deps::Refresh::IfOld)?;
            for spec in &args.packages {
                let (name, version) = pick_version(&registry, spec)?;
                added.push((
                    name,
                    DependencySource::Registry {
                        version: version.clone(),
                    },
                    version,
                ));
            }
        }
    }

    edit_and_install(|mut text| {
        for (name, source, _) in &added {
            let dep = Dependency {
                source: source.clone(),
                cmake_args: args.cmake_args.clone(),
            };
            let section = if args.dev {
                Section::Dev
            } else {
                Section::Normal
            };
            text = cxpm_manifest::add_dependency(&text, section, name, &dep)?;
        }
        Ok(text)
    })?;
    for (name, _, version) in &added {
        eprintln!("  Added {name} {version}");
    }
    Ok(())
}

/// `name` → newest version (written as caret `X.Y.Z`); `name@req` → check
/// some version matches.
fn pick_version(registry: &Registry, spec: &str) -> Result<(String, String)> {
    let (name, req) = match spec.split_once('@') {
        Some((n, r)) => (n, Some(r)),
        None => (spec, None),
    };
    let Some(pkg) = registry.get(name) else {
        if registry.skipped(name).is_some() {
            bail!(
                "`{name}` needs a newer cxpm. Update cxpm (run its installer again), then try again."
            );
        }
        let similar: Vec<String> = registry
            .search(&name[..name.len().min(3)])
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let hint = if similar.is_empty() {
            "run `cxpm search` to list available packages".to_string()
        } else {
            format!("similar: {}", similar.join(", "))
        };
        bail!(
            "`{name}` is not in the registry ({hint}).\n  \
             Any library on GitHub works too: cxpm add {name} --git <repository URL> --tag <version>"
        );
    };
    match req {
        None => Ok((
            name.to_string(),
            pkg.latest().context("package has no versions")?.to_string(),
        )),
        Some(r) => {
            let parsed = VersionReq::parse(r).with_context(|| format!("invalid version `{r}`"))?;
            if !pkg.versions.iter().any(|v| parsed.matches(&v.semver())) {
                let available: Vec<&str> =
                    pkg.versions.iter().map(|v| v.version.as_str()).collect();
                bail!(
                    "no version of `{name}` matches {r} (available: {})",
                    available.join(", ")
                );
            }
            Ok((name.to_string(), r.to_string()))
        }
    }
}

pub fn remove(names: Vec<String>) -> Result<()> {
    edit_and_install(|mut text| {
        for name in &names {
            text = cxpm_manifest::remove_dependency(&text, name)?
                .with_context(|| format!("`{name}` is not a dependency"))?;
        }
        Ok(text)
    })?;
    for name in &names {
        eprintln!("  Removed {name}");
    }
    Ok(())
}

/// Rewrite cxpm.toml, then install. If installing fails, put the old file back.
fn edit_and_install(edit: impl FnOnce(String) -> Result<String>) -> Result<()> {
    let opts = BuildOpts::default();
    let root = Project::load(&opts, vec![])?.root;
    let path = root.join(cxpm_manifest::FILE_NAME);
    let original = fs::read_to_string(&path)?;
    let updated = edit(original.clone())?;
    fs::write(&path, &updated)?;

    let result = Project::load(&opts, vec![]).and_then(|p| deps::install(&p, false));
    if let Err(e) = result {
        restore(&path, &original);
        return Err(e.context("cxpm.toml was left unchanged"));
    }
    Ok(())
}

fn restore(path: &Path, original: &str) {
    if let Err(e) = fs::write(path, original) {
        eprintln!("error: could not restore {}: {e}", path.display());
    }
}

pub fn search(term: Option<String>, json: bool) -> Result<()> {
    let registry = deps::registry(deps::Refresh::IfOld)?;
    let found = registry.search(term.as_deref().unwrap_or(""));
    if json {
        let list: Vec<_> = found
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "version": p.latest().map(|v| v.to_string()),
                    "description": p.description,
                    "homepage": p.homepage,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(());
    }
    if found.is_empty() {
        bail!("no packages match `{}`", term.unwrap_or_default());
    }
    let rows: Vec<_> = found
        .iter()
        .map(|p| {
            let latest = p.latest().map(|v| v.to_string()).unwrap_or_default();
            (p.name.as_str(), latest, p.description.as_str())
        })
        .collect();
    let width = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    let version_width = rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    for (name, latest, description) in rows {
        println!("{name:width$}  {latest:version_width$}  {description}");
    }
    Ok(())
}
