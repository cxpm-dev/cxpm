//! Which `ninja` to run: the one on PATH, else cxpm's own copy, downloaded
//! once into `$CXPM_HOME/tools`, so users don't have to install it.

use anyhow::{Result, anyhow};
use cxpm_fetch::{Store, tools};
use std::env;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The ninja on PATH, if any.
fn on_path() -> Option<PathBuf> {
    tools::find_on_path("ninja", &env::var_os("PATH").unwrap_or_default())
}

/// cxpm's own ninja release for this system, and where it lives.
fn managed() -> Result<(tools::Tool, Store)> {
    let tool = tools::ninja(env::consts::OS, env::consts::ARCH).ok_or_else(|| {
        anyhow!(
            "`ninja` was not found on PATH, and there is no ninja download for this \
             system. Install it (e.g. `sudo apt install ninja-build`)"
        )
    })?;
    Ok((tool, Store::new(Store::default_root()?)))
}

/// The ninja executable to use, downloading cxpm's copy the first time it's needed.
pub fn path() -> Result<PathBuf> {
    static NINJA: OnceLock<PathBuf> = OnceLock::new();
    if let Some(p) = NINJA.get() {
        return Ok(p.clone());
    }
    let found = match on_path() {
        Some(p) => p,
        None => {
            let (tool, store) = managed()?;
            if !store.tool_path(&tool).is_file() {
                eprintln!(
                    "  Downloading ninja {} (no ninja on PATH; first time only)",
                    tool.version
                );
            }
            store
                .tool(&tool)
                .map_err(|e| anyhow!("could not download ninja: {e}"))?
        }
    };
    Ok(NINJA.get_or_init(|| found).clone())
}

/// `-DCMAKE_MAKE_PROGRAM=...` so CMake's Ninja generator uses the same ninja.
pub fn cmake_arg() -> Result<String> {
    Ok(format!(
        "-DCMAKE_MAKE_PROGRAM={}",
        cxpm_build::path_text(&path()?)
    ))
}

/// cxpm's ninja when there is none on PATH and cxpm has already downloaded
/// one (for commands printed for the user to run themselves).
pub fn managed_if_needed() -> Option<PathBuf> {
    if on_path().is_some() {
        return None;
    }
    let (tool, store) = managed().ok()?;
    Some(store.tool_path(&tool)).filter(|p| p.is_file())
}
