//! Download and unpack dependency sources into the shared store.
//!
//! The store (`$CXPM_HOME`, default `~/.cxpm`) keeps one read-only copy of
//! each exact source version under `src/<name>-<pin>`. Once a version is in
//! the store, fetching it again needs no network.
//!
//! Uses the `git`, `curl` and `tar` commands rather than libraries: they are
//! installed almost everywhere, and handle proxies, credentials and archive
//! formats the way users already expect. Zip archives are unpacked in-process
//! (GNU tar can't read them). Build tools cxpm downloads for itself (ninja)
//! live in [`tools`].

pub mod tools;

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Git {
        url: String,
        reference: GitRef,
    },
    /// A tarball or zip archive. Without `sha256` the fetch fails and reports
    /// the actual hash to add. `sha256` may also hold a SHA-512 (128 hex
    /// characters, as vcpkg records them).
    Url {
        url: String,
        sha256: Option<String>,
        /// Other places with the very same file, tried in order when `url`
        /// fails. Not part of [`Source::spec`]: the checksum is what counts.
        mirrors: Vec<String>,
    },
    /// A local directory, used in place. Must be absolute.
    Path(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitRef {
    DefaultBranch,
    Tag(String),
    Branch(String),
    Rev(String),
}

impl Source {
    /// A string that identifies this request, stored in the lockfile. If it
    /// changes, the locked version no longer applies.
    pub fn spec(&self) -> String {
        match self {
            Source::Git { url, reference } => match reference {
                GitRef::DefaultBranch => format!("git+{url}"),
                GitRef::Tag(t) => format!("git+{url}?tag={t}"),
                GitRef::Branch(b) => format!("git+{url}?branch={b}"),
                GitRef::Rev(r) => format!("git+{url}?rev={r}"),
            },
            Source::Url {
                url,
                sha256: Some(s),
                ..
            } => {
                let algo = if s.len() == 128 { "sha512" } else { "sha256" };
                format!("url+{url}#{algo}={s}")
            }
            Source::Url {
                url, sha256: None, ..
            } => format!("url+{url}"),
            Source::Path(p) => format!("path+{}", p.display()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub dir: PathBuf,
    /// Git commit or tarball sha256; None for path sources.
    pub pin: Option<String>,
    /// False when the store already had it.
    pub downloaded: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("{0}")]
    Message(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
}

fn msg(s: impl Into<String>) -> FetchError {
    FetchError::Message(s.into())
}

fn io_err(context: impl Into<String>) -> impl FnOnce(io::Error) -> FetchError {
    let context = context.into();
    move |source| FetchError::Io { context, source }
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Store { root: root.into() }
    }

    /// `$CXPM_HOME`, or `.cxpm` in the home directory (`%USERPROFILE%` on Windows).
    pub fn default_root() -> Result<PathBuf, FetchError> {
        if let Some(home) = env::var_os("CXPM_HOME") {
            return Ok(PathBuf::from(home));
        }
        env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).join(".cxpm"))
            .ok_or_else(|| msg("cannot find the home directory; set CXPM_HOME"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Make `source` available locally. With `pin` (from the lockfile), fetch
    /// exactly that version, and skip the network if the store has it.
    pub fn fetch(
        &self,
        name: &str,
        source: &Source,
        pin: Option<&str>,
    ) -> Result<Fetched, FetchError> {
        match source {
            Source::Path(path) => {
                if !path.is_dir() {
                    return Err(msg(format!("path {} is not a directory", path.display())));
                }
                Ok(Fetched {
                    dir: path.clone(),
                    pin: None,
                    downloaded: false,
                })
            }
            Source::Git { url, reference } => self.fetch_git(name, url, reference, pin),
            Source::Url {
                url,
                sha256,
                mirrors,
            } => self.fetch_url(name, url, mirrors, sha256.as_deref(), pin),
        }
    }

    fn src_dir(&self, name: &str, pin: &str) -> PathBuf {
        let short = &pin[..pin.len().min(16)];
        self.root.join("src").join(format!("{name}-{short}"))
    }

    fn cached(&self, name: &str, pin: Option<&str>) -> Option<Fetched> {
        let pin = pin?;
        let dir = self.src_dir(name, pin);
        dir.is_dir().then(|| Fetched {
            dir,
            pin: Some(pin.to_string()),
            downloaded: false,
        })
    }

    fn temp_dir(&self) -> Result<tempfile::TempDir, FetchError> {
        let tmp = self.root.join("tmp");
        fs::create_dir_all(&tmp).map_err(io_err(format!("creating {}", tmp.display())))?;
        tempfile::tempdir_in(&tmp).map_err(io_err("creating a temporary directory"))
    }

    /// Move a finished directory into the store. If another process got
    /// there first, keep theirs.
    fn install(&self, from: &Path, name: &str, pin: &str) -> Result<PathBuf, FetchError> {
        let dir = self.src_dir(name, pin);
        if !dir.exists() {
            fs::create_dir_all(dir.parent().unwrap()).map_err(io_err("creating the store"))?;
            if let Err(e) = fs::rename(from, &dir)
                && !dir.exists()
            {
                return Err(io_err(format!("moving source into {}", dir.display()))(e));
            }
        }
        Ok(dir)
    }

    fn fetch_git(
        &self,
        name: &str,
        url: &str,
        reference: &GitRef,
        pin: Option<&str>,
    ) -> Result<Fetched, FetchError> {
        if let Some(hit) = self.cached(name, pin) {
            return Ok(hit);
        }
        let tmp = self.temp_dir()?;
        let checkout = tmp.path().join("src");

        let mut clone = Command::new("git");
        clone.args(["clone", "--quiet", "--recurse-submodules"]);
        if pin.is_none()
            && let GitRef::Tag(r) | GitRef::Branch(r) = reference
        {
            clone.args(["--branch", r]);
        }
        clone.arg(url).arg(&checkout);
        run(&mut clone)?;

        let target = pin.or(match reference {
            GitRef::Rev(r) => Some(r.as_str()),
            _ => None,
        });
        if let Some(target) = target {
            run(Command::new("git")
                .arg("-C")
                .arg(&checkout)
                .args(["checkout", "--quiet", "--detach", target]))?;
        }
        let commit = run(Command::new("git")
            .arg("-C")
            .arg(&checkout)
            .args(["rev-parse", "HEAD"]))?
        .trim()
        .to_string();
        if let Some(pin) = pin
            && commit != pin
        {
            return Err(msg(format!(
                "expected commit {pin} from {url}, got {commit}"
            )));
        }

        remove_dir_forcefully(&checkout.join(".git")).map_err(io_err("removing .git"))?;
        let dir = self.install(&checkout, name, &commit)?;
        Ok(Fetched {
            dir,
            pin: Some(commit),
            downloaded: true,
        })
    }

    fn fetch_url(
        &self,
        name: &str,
        url: &str,
        mirrors: &[String],
        expected: Option<&str>,
        pin: Option<&str>,
    ) -> Result<Fetched, FetchError> {
        if let Some(hit) = self.cached(name, pin.or(expected)) {
            return Ok(hit);
        }
        let tmp = self.temp_dir()?;
        let archive = tmp.path().join("archive");
        let urls: Vec<&str> = std::iter::once(url)
            .chain(mirrors.iter().map(String::as_str))
            .collect();
        let mut failures = Vec::new();
        let mut actual = None;
        for (i, url) in urls.iter().enumerate() {
            let last = i + 1 == urls.len();
            match download_checked(url, &archive, expected, last) {
                Ok(sha) => {
                    actual = Some(sha);
                    break;
                }
                Err(e) => failures.push(e.to_string()),
            }
        }
        let actual = actual.ok_or_else(|| msg(failures.join("\n")))?;

        let unpack = tmp.path().join("unpack");
        fs::create_dir(&unpack).map_err(io_err("creating unpack directory"))?;
        // Zip archives are recognized by their first bytes, not the URL.
        let bytes = fs::read(&archive).map_err(io_err("reading the download"))?;
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
            tools::unzip_all(&bytes, &unpack).map_err(|e| msg(format!("{url}: {e}")))?;
        } else {
            run(Command::new("tar")
                .arg("-xf")
                .arg(&archive)
                .arg("-C")
                .arg(&unpack))?;
        }
        let root = single_subdir(&unpack)?.unwrap_or(unpack);

        let dir = self.install(&root, name, &actual)?;
        Ok(Fetched {
            dir,
            pin: Some(actual),
            downloaded: true,
        })
    }
}

/// Download `url` and check it against `expected`. Returns the SHA-256, which
/// is always the pin (store folder, lockfile); a SHA-512 is only checked.
fn download_checked(
    url: &str,
    archive: &Path,
    expected: Option<&str>,
    patient: bool,
) -> Result<String, FetchError> {
    tools::download(url, archive, patient)?;
    let actual = sha256_file(archive)?;
    let Some(expected) = expected else {
        return Err(msg(format!(
            "no sha256 given for {url}\n  add this to the dependency: sha256 = \"{actual}\""
        )));
    };
    let got = if expected.len() == 128 {
        sha512_file(archive)?
    } else {
        actual.clone()
    };
    if !expected.eq_ignore_ascii_case(&got) {
        return Err(msg(format!(
            "checksum mismatch for {url}\n  expected: {expected}\n  actual:   {got}"
        )));
    }
    Ok(actual)
}

/// Like `fs::remove_dir_all`, but also removes read-only files (git marks its
/// object files read-only, which Windows refuses to delete).
fn remove_dir_forcefully(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            remove_dir_forcefully(&path)?;
        } else {
            let mut perms = fs::metadata(&path)?.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            fs::set_permissions(&path, perms)?;
        }
    }
    fs::remove_dir_all(dir)
}

/// Tarballs usually wrap everything in one top-level folder (`fmt-11.0.2/`).
/// If so, use that folder as the package root.
fn single_subdir(dir: &Path) -> Result<Option<PathBuf>, FetchError> {
    let entries: Vec<_> = fs::read_dir(dir)
        .map_err(io_err("reading unpacked archive"))?
        .collect::<Result<_, _>>()
        .map_err(io_err("reading unpacked archive"))?;
    Ok(match entries.as_slice() {
        [only] if only.path().is_dir() => Some(only.path()),
        _ => None,
    })
}

pub fn sha512_file(path: &Path) -> Result<String, FetchError> {
    let mut file = fs::File::open(path).map_err(io_err(format!("opening {}", path.display())))?;
    let mut hasher = sha2::Sha512::new();
    io::copy(&mut file, &mut hasher).map_err(io_err(format!("reading {}", path.display())))?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub fn sha256_file(path: &Path) -> Result<String, FetchError> {
    let mut file = fs::File::open(path).map_err(io_err(format!("opening {}", path.display())))?;
    let mut hasher = Sha256::new();
    io::copy(&mut file, &mut hasher).map_err(io_err(format!("reading {}", path.display())))?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Run a command; on failure, report the command and its stderr.
fn run(cmd: &mut Command) -> Result<String, FetchError> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let output = cmd.output().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            msg(format!("`{program}` is required but was not found on PATH"))
        }
        _ => io_err(format!("running {program}"))(e),
    })?;
    if !output.status.success() {
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        return Err(msg(format!(
            "`{program} {}` failed:\n{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_identify_the_request() {
        let git = |reference| Source::Git {
            url: "https://x/y".into(),
            reference,
        };
        assert_eq!(git(GitRef::DefaultBranch).spec(), "git+https://x/y");
        assert_eq!(
            git(GitRef::Tag("v1".into())).spec(),
            "git+https://x/y?tag=v1"
        );
        assert_eq!(
            git(GitRef::Branch("dev".into())).spec(),
            "git+https://x/y?branch=dev"
        );
        assert_eq!(
            git(GitRef::Rev("abc".into())).spec(),
            "git+https://x/y?rev=abc"
        );
        assert_eq!(
            Source::Url {
                url: "https://x/a.tar.gz".into(),
                sha256: Some("ff".into()),
                mirrors: vec!["https://y/a.tar.gz".into()],
            }
            .spec(),
            "url+https://x/a.tar.gz#sha256=ff"
        );
        assert_eq!(Source::Path("/a/b".into()).spec(), "path+/a/b");
    }

    #[test]
    fn missing_tools_are_reported_clearly() {
        let err = run(&mut Command::new("cxpm-no-such-tool")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`cxpm-no-such-tool` is required but was not found on PATH"
        );
    }

    #[test]
    fn single_subdir_detection() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("pkg-1.0")).unwrap();
        assert_eq!(
            single_subdir(tmp.path()).unwrap(),
            Some(tmp.path().join("pkg-1.0"))
        );
        fs::write(tmp.path().join("README"), "").unwrap();
        assert_eq!(single_subdir(tmp.path()).unwrap(), None);
    }
}
