//! The package list. A copy of `registry/index/` is downloaded (git, sparse
//! and shallow) into `$CXPM_HOME/index`, so new and fixed recipes reach users
//! without a new cxpm. It is merged with the copy built into cxpm: the more
//! recently changed one wins, and either fills in what the other lacks.
//! Without a network the last download (or the built-in copy) is used.

use anyhow::{Context, Result, bail};
use cxpm_registry::{BUILTIN_TIME, Registry};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// Where the package list comes from (`$CXPM_INDEX_URL` overrides it; an
/// empty value turns downloading off).
pub const DEFAULT_URL: &str = "https://github.com/cxpm-dev/cxpm.git";
const SUBDIR: &str = "registry/index";
/// How old the download may be before commands that look packages up
/// (`add`, `search`, `init --template`) fetch it again.
const MAX_AGE: Duration = Duration::from_secs(60 * 60);
const STAMP: &str = ".cxpm-fetched";
/// The checked-out commit: "<unix time> <hash>".
const COMMIT: &str = ".cxpm-commit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// Use what is there (builds).
    Never,
    /// Download again if older than [`MAX_AGE`] (looking packages up).
    IfOld,
    /// Download now (`cxpm update`, or a recipe wasn't found).
    Now,
}

/// The merged package list. A failed download is not an error: it says so
/// (unless `refresh` is [`Refresh::Never`]) and uses what it has.
pub fn load(home: &Path, refresh: Refresh) -> Registry {
    let builtin = Registry::builtin();
    let Some(url) = url() else {
        return builtin;
    };
    let dir = home.join("index");
    if wants_update(&dir, refresh)
        && let Err(e) = update(&url, &dir)
    {
        let using = if read(&dir).is_some() {
            "the last downloaded list"
        } else {
            "the list built into cxpm"
        };
        eprintln!(
            "note: couldn't update the package list ({}); using {using}",
            reason(&url, &format!("{e:#}"))
        );
    }
    match read(&dir) {
        Some((downloaded, time)) if time >= BUILTIN_TIME => builtin.overlay(downloaded),
        Some((downloaded, _)) => downloaded.overlay(builtin),
        None => builtin,
    }
}

/// Download the list now. `Ok(true)` if it changed.
pub fn refresh(home: &Path) -> Result<bool> {
    let Some(url) = url() else {
        return Ok(false);
    };
    let dir = home.join("index");
    let before = fs::read_to_string(dir.join(COMMIT)).ok();
    update(&url, &dir)?;
    Ok(fs::read_to_string(dir.join(COMMIT)).ok() != before)
}

fn url() -> Option<String> {
    match std::env::var("CXPM_INDEX_URL") {
        Ok(u) if u.trim().is_empty() => None,
        Ok(u) => Some(u),
        Err(_) => Some(DEFAULT_URL.to_string()),
    }
}

fn wants_update(dir: &Path, refresh: Refresh) -> bool {
    match refresh {
        Refresh::Never => false,
        Refresh::Now => true,
        Refresh::IfOld => fs::metadata(dir.join(STAMP))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_none_or(|age| age > MAX_AGE),
    }
}

/// The downloaded list and when it was last changed, if there is one.
fn read(dir: &Path) -> Option<(Registry, u64)> {
    let commit = fs::read_to_string(dir.join(COMMIT)).ok()?;
    let time = commit.split_whitespace().next()?.parse().ok()?;
    let registry = Registry::from_dir_lenient(&dir.join(SUBDIR)).ok()?;
    Some((registry, time))
}

/// Clone (first time) or fetch the newest commit of `url`, checking out only
/// `registry/index`.
fn update(url: &str, dir: &Path) -> Result<()> {
    if dir.join(".git").is_dir() {
        git(
            dir,
            &["fetch", "--depth", "1", "--no-tags", "origin", "HEAD"],
        )?;
        git(dir, &["reset", "--hard", "--quiet", "FETCH_HEAD"])?;
    } else {
        let parent = dir.parent().context("index folder has no parent")?;
        fs::create_dir_all(parent)
            .with_context(|| format!("couldn't create {}", parent.display()))?;
        let tmp = temp_sibling(dir);
        let _ = fs::remove_dir_all(&tmp);
        let tmp_str = tmp.to_string_lossy().into_owned();
        let cloned = git(
            parent,
            &[
                "clone",
                "--depth",
                "1",
                "--no-tags",
                "--filter=blob:none",
                "--sparse",
                "--quiet",
                url,
                &tmp_str,
            ],
        )
        .and_then(|_| git(&tmp, &["sparse-checkout", "set", SUBDIR]));
        if let Err(e) = cloned {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        let _ = fs::remove_dir_all(dir);
        fs::rename(&tmp, dir).with_context(|| format!("couldn't move into {}", dir.display()))?;
    }
    if !dir.join(SUBDIR).is_dir() {
        bail!("{url} has no {SUBDIR} folder");
    }
    let commit = git(dir, &["log", "-1", "--format=%ct %H"])?;
    fs::write(dir.join(COMMIT), commit.trim())?;
    fs::write(dir.join(STAMP), "")?;
    Ok(())
}

fn temp_sibling(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    dir.with_file_name(name)
}

/// Run git without ever asking for a password (a private or missing
/// repository fails instead of prompting), giving up on stalled downloads.
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "http.lowSpeedLimit=1000",
            "-c",
            "http.lowSpeedTime=15",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .output()
        .context("couldn't run git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Why a download failed, in a few words.
fn reason(url: &str, error: &str) -> String {
    let lower = error.to_lowercase();
    if [
        "could not read username",
        "authentication",
        "repository not found",
    ]
    .iter()
    .any(|m| lower.contains(m))
    {
        format!("{url} isn't public")
    } else if ["could not resolve host", "unable to access", "timed out"]
        .iter()
        .any(|m| lower.contains(m))
    {
        format!("can't reach {url}; offline?")
    } else {
        summary(error).to_string()
    }
}

fn summary(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty() && !l.starts_with("warning:"))
        .unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_short() {
        let url = DEFAULT_URL;
        let private = "git clone: fatal: could not read Username for 'https://github.com': \
                       terminal prompts disabled";
        assert_eq!(reason(url, private), format!("{url} isn't public"));
        let offline = "git fetch: fatal: unable to access 'https://github.com/cxpm-dev/cxpm.git/': \
                       Could not resolve host: github.com";
        assert_eq!(reason(url, offline), format!("can't reach {url}; offline?"));
        let other = "git clone: warning: filtering not recognized\nfatal: something else";
        assert_eq!(reason(url, other), "fatal: something else");
    }
}
