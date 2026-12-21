//! Fetch from real local git repos and tarballs (no network needed).

use cxpm_fetch::{GitRef, Source, Store, sha256_file};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn have(tools: &[&str]) -> bool {
    let missing: Vec<_> = tools
        .iter()
        .filter(|t| Command::new(t).arg("--version").output().is_err())
        .collect();
    if !missing.is_empty() && std::env::var_os("CI").is_some() {
        panic!("required in CI: {missing:?}");
    }
    if !missing.is_empty() {
        eprintln!("skipping: missing {missing:?}");
    }
    missing.is_empty()
}

/// Run git with the user's config ignored, so signing hooks etc. don't interfere.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        // A config file that doesn't exist counts as empty.
        .env(
            "GIT_CONFIG_GLOBAL",
            std::env::temp_dir().join("cxpm-no-gitconfig"),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repo with two commits: v1 (tagged) and v2 (on main).
fn make_repo(dir: &Path) -> (String, String) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join("version.txt"), "v1").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "v1"]);
    git(dir, &["tag", "v1"]);
    let v1 = git(dir, &["rev-parse", "HEAD"]);
    fs::write(dir.join("version.txt"), "v2").unwrap();
    git(dir, &["commit", "-q", "-am", "v2"]);
    let v2 = git(dir, &["rev-parse", "HEAD"]);
    (v1, v2)
}

fn git_source(repo: &Path, reference: GitRef) -> Source {
    Source::Git {
        url: repo.display().to_string(),
        reference,
    }
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap()
}

#[test]
fn git_tag_branch_and_rev() {
    if !have(&["git"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let (v1, v2) = make_repo(&repo);
    let store = Store::new(tmp.path().join("store"));

    let tag = store
        .fetch("lib", &git_source(&repo, GitRef::Tag("v1".into())), None)
        .unwrap();
    assert_eq!(tag.pin.as_deref(), Some(v1.as_str()));
    assert_eq!(read(&tag.dir, "version.txt"), "v1");
    assert!(
        !tag.dir.join(".git").exists(),
        "store copies are plain trees"
    );
    assert!(tag.downloaded);

    let head = store
        .fetch("lib", &git_source(&repo, GitRef::DefaultBranch), None)
        .unwrap();
    assert_eq!(head.pin.as_deref(), Some(v2.as_str()));

    let branch = store
        .fetch(
            "lib",
            &git_source(&repo, GitRef::Branch("main".into())),
            None,
        )
        .unwrap();
    assert_eq!(branch.pin.as_deref(), Some(v2.as_str()));

    let rev = store
        .fetch(
            "lib",
            &git_source(&repo, GitRef::Rev(v1[..10].into())),
            None,
        )
        .unwrap();
    assert_eq!(rev.pin.as_deref(), Some(v1.as_str()));
}

#[test]
fn pinned_git_ignores_newer_commits_and_works_offline() {
    if !have(&["git"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let (v1, _) = make_repo(&repo);
    let store = Store::new(tmp.path().join("store"));
    let src = git_source(&repo, GitRef::Branch("main".into()));

    let pinned = store.fetch("lib", &src, Some(&v1)).unwrap();
    assert_eq!(read(&pinned.dir, "version.txt"), "v1");

    fs::remove_dir_all(&repo).unwrap(); // upstream gone: must come from the store
    let again = store.fetch("lib", &src, Some(&v1)).unwrap();
    assert_eq!(again.dir, pinned.dir);
    assert!(!again.downloaded);
}

#[test]
fn bad_git_url_reports_git_error() {
    if !have(&["git"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("store"));
    let src = git_source(&tmp.path().join("missing"), GitRef::DefaultBranch);
    let err = store.fetch("lib", &src, None).unwrap_err().to_string();
    assert!(err.contains("git clone"), "{err}");
}

/// `pkg-1.0/version.txt` packed as a .tar.gz, served as a file:// URL.
fn make_tarball(dir: &Path) -> (String, String) {
    let pkg = dir.join("pkg-1.0");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("version.txt"), "tarball").unwrap();
    let archive = dir.join("pkg-1.0.tar.gz");
    let ok = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(dir)
        .arg("pkg-1.0")
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let sha = sha256_file(&archive).unwrap();
    let p = archive.to_string_lossy().replace('\\', "/");
    let url = if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    };
    (url, sha)
}

fn url_source(url: &str, sha256: Option<&str>) -> Source {
    Source::Url {
        url: url.into(),
        sha256: sha256.map(Into::into),
        mirrors: vec![],
    }
}

#[test]
fn mirrors_are_used_when_the_first_url_fails() {
    if !have(&["curl", "tar"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (good, sha) = make_tarball(tmp.path());
    let missing = format!("{good}.missing");
    // Another file under the right name: refused by its checksum.
    fs::write(tmp.path().join("other"), "not the tarball").unwrap();
    let wrong = format!("{}/other", good.rsplit_once('/').unwrap().0);
    let source = |mirrors: &[&String]| Source::Url {
        url: missing.clone(),
        sha256: Some(sha.clone()),
        mirrors: mirrors.iter().map(|m| m.to_string()).collect(),
    };

    let store = Store::new(tmp.path().join("store"));
    let got = store.fetch("pkg", &source(&[&wrong, &good]), None).unwrap();
    assert_eq!(got.pin.as_deref(), Some(sha.as_str()));
    assert_eq!(read(&got.dir, "version.txt"), "tarball");

    // Every place failed: all of them are named, and nothing is stored.
    let store = Store::new(tmp.path().join("store2"));
    let err = store
        .fetch("pkg", &source(&[&wrong]), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains(&missing), "{err}");
    assert!(
        err.contains(&format!("checksum mismatch for {wrong}")),
        "{err}"
    );
    assert!(!tmp.path().join("store2/src").exists());
}

#[test]
fn tarball_is_verified_and_unwrapped() {
    if !have(&["curl", "tar"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (url, sha) = make_tarball(tmp.path());
    let store = Store::new(tmp.path().join("store"));

    let got = store
        .fetch("pkg", &url_source(&url, Some(&sha)), None)
        .unwrap();
    assert_eq!(got.pin.as_deref(), Some(sha.as_str()));
    assert_eq!(read(&got.dir, "version.txt"), "tarball"); // top-level folder stripped

    let again = store
        .fetch("pkg", &url_source(&url, Some(&sha)), Some(&sha))
        .unwrap();
    assert!(!again.downloaded);
}

#[test]
fn tarball_with_wrong_hash_fails() {
    if !have(&["curl", "tar"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (url, sha) = make_tarball(tmp.path());
    let store = Store::new(tmp.path().join("store"));
    let wrong = "0".repeat(64);
    let err = store
        .fetch("pkg", &url_source(&url, Some(&wrong)), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("checksum mismatch"), "{err}");
    assert!(err.contains(&sha), "{err}");
    assert!(
        !tmp.path().join("store/src").exists(),
        "nothing stored on failure"
    );
}

#[test]
fn tarball_without_hash_suggests_one() {
    if !have(&["curl", "tar"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (url, sha) = make_tarball(tmp.path());
    let store = Store::new(tmp.path().join("store"));
    let err = store
        .fetch("pkg", &url_source(&url, None), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains(&format!("sha256 = \"{sha}\"")), "{err}");
}

#[test]
fn path_sources_are_used_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("store"));
    let dir = PathBuf::from(tmp.path());
    let got = store
        .fetch("local", &Source::Path(dir.clone()), None)
        .unwrap();
    assert_eq!(got.dir, dir);
    assert_eq!(got.pin, None);

    let err = store
        .fetch("local", &Source::Path(dir.join("nope")), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("not a directory"), "{err}");
}
