//! Helpers shared by the end-to-end tests.
#![allow(dead_code)] // each test file uses a different subset

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Run cxpm in `dir`. The store points somewhere unusable, so tests without
/// dependencies can never touch the real `~/.cxpm`. Downloading the package
/// list is off (`CXPM_INDEX_URL=`) unless `env` sets it.
pub fn cxpm(dir: &Path, args: &[&str]) -> Output {
    cxpm_with_home(dir, Path::new("/nonexistent/cxpm-home"), args)
}

pub fn cxpm_with_home(dir: &Path, home: &Path, args: &[&str]) -> Output {
    cxpm_with_env(dir, &[("CXPM_HOME", home)], args)
}

pub fn cxpm_with_env(dir: &Path, env: &[(&str, &Path)], args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cxpm"));
    cmd.args(args).current_dir(dir).env("CXPM_INDEX_URL", "");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().expect("failed to run cxpm")
}

/// Run cxpm in `dir` with `input` on stdin.
pub fn cxpm_with_input(dir: &Path, args: &[&str], input: &str) -> Output {
    cxpm_with_input_env(
        dir,
        args,
        input,
        &[("CXPM_HOME", Path::new("/nonexistent/cxpm-home"))],
    )
}

/// Run cxpm in `dir` with `input` on stdin and `env` set.
pub fn cxpm_with_input_env(
    dir: &Path,
    args: &[&str],
    input: &str,
    env: &[(&str, &Path)],
) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cxpm"));
    cmd.args(args).current_dir(dir).env("CXPM_INDEX_URL", "");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run cxpm");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().expect("failed to run cxpm")
}

/// Output with Windows `\r\n` line endings normalized to `\n`.
pub fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")
}

pub fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n")
}

/// A program name, with `.exe` on Windows.
pub fn exe(path: &str) -> String {
    format!("{path}{}", std::env::consts::EXE_SUFFIX)
}

/// A path with `/` separators: safe inside TOML strings and accepted by
/// git, curl and CMake on every OS.
pub fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A `file://` URL for a local file (`file:///C:/...` on Windows).
pub fn file_url(path: &Path) -> String {
    let p = slash(path);
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

#[track_caller]
pub fn assert_ok(o: &Output) {
    assert!(
        o.status.success(),
        "cxpm failed\n--- stdout\n{}\n--- stderr\n{}",
        stdout(o),
        stderr(o)
    );
}

#[track_caller]
pub fn assert_fails_with(o: &Output, text: &str) {
    assert!(
        !o.status.success(),
        "expected failure\n--- stderr\n{}",
        stderr(o)
    );
    assert!(
        stderr(o).contains(text),
        "expected `{text}` in stderr:\n{}",
        stderr(o)
    );
}

/// True if every tool is installed. Locally, missing tools skip the test;
/// in CI (`CI` set) they fail it.
/// Windows with MinGW (gcc) rather than clang + Visual Studio, decided the
/// way cxpm decides: `$CXX -dumpmachine`. No sanitizers there.
pub fn mingw() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let cxx = std::env::var("CXX").unwrap_or_else(|_| "clang++".into());
    Command::new(cxx)
        .arg("-dumpmachine")
        .output()
        .is_ok_and(|o| {
            let t = String::from_utf8_lossy(&o.stdout);
            t.contains("mingw") || t.trim().ends_with("windows-gnu")
        })
}

pub fn have(tools: &[&str]) -> bool {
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

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// Copy `tests/fixtures/<name>` into a fresh temp dir.
pub fn fixture(name: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dst = tmp.path().join(name);
    copy_dir(&fixtures_dir().join(name), &dst);
    (tmp, dst)
}

pub fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// Replace `{{KEY}}` placeholders in a file.
pub fn fill(path: &Path, vars: &[(&str, &str)]) {
    let mut text = fs::read_to_string(path).unwrap();
    for (k, v) in vars {
        text = text.replace(&format!("{{{{{k}}}}}"), v);
    }
    fs::write(path, text).unwrap();
}

/// Run git with the user's config ignored (no signing hooks etc.).
pub fn git(dir: &Path, args: &[&str]) -> String {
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

pub fn git_init_commit(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "initial"]);
}

pub const TOOLS: &[&str] = &["ninja", "cmake", "git", "curl", "tar", "pkg-config"];

/// A temp world: upstream "servers" (git repos, tarballs), a package index,
/// a private store, and copies of app fixtures wired to them.
pub struct World {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    /// `$CXPM_REGISTRY` for every cxpm call (starts empty).
    pub index: PathBuf,
    pub greet_git: PathBuf,
    pub greet_rev: String,
    /// textlib depending on greet via git.
    pub textlib_git: PathBuf,
    /// textlib depending on greet via the registry (`greet = "^1"`).
    pub textlib_reg_git: PathBuf,
    pub mathlib_tarball: PathBuf,
    pub mathlib_url: String,
    pub mathlib_sha: String,
    pub calclib_url: String,
    pub calclib_sha: String,
}

impl World {
    pub fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let deps = fixtures_dir().join("deps");

        let greet_git = root.join("upstream/greet");
        copy_dir(&deps.join("greet"), &greet_git);
        git_init_commit(&greet_git);
        let greet_rev = git(&greet_git, &["rev-parse", "HEAD"]);

        let textlib = |dir: &str, greet_dep: &str| {
            let path = root.join("upstream").join(dir);
            copy_dir(&deps.join("textlib"), &path);
            fill(&path.join("cxpm.toml"), &[("GREET_DEP", greet_dep)]);
            git_init_commit(&path);
            path
        };
        let textlib_git = textlib("textlib", &format!("{{ git = \"{}\" }}", slash(&greet_git)));
        let textlib_reg_git = textlib("textlib-reg", "\"^1\"");

        let (mathlib_tarball, mathlib_url, mathlib_sha) = tarball(&root, &deps, "mathlib");
        let (_, calclib_url, calclib_sha) = tarball(&root, &deps, "calclib");

        let index = root.join("index");
        fs::create_dir_all(&index).unwrap();
        World {
            home: root.join("cxpm-home"),
            _tmp: tmp,
            root,
            index,
            greet_git,
            greet_rev,
            textlib_git,
            textlib_reg_git,
            mathlib_tarball,
            mathlib_url,
            mathlib_sha,
            calclib_url,
            calclib_sha,
        }
    }

    /// Copy an app fixture into the world and fill in the upstream locations.
    pub fn app(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        copy_dir(&fixtures_dir().join(name), &dir);
        fill(
            &dir.join("cxpm.toml"),
            &[
                ("TEXTLIB_GIT", &slash(&self.textlib_git)),
                ("GREET_GIT", &slash(&self.greet_git)),
                ("MATHLIB_URL", &self.mathlib_url),
                ("MATHLIB_SHA", &self.mathlib_sha),
            ],
        );
        dir
    }

    /// A fresh `cxpm init` project with `main.cpp` replaced.
    pub fn new_project(&self, name: &str, main_cpp: &str) -> PathBuf {
        assert_ok(&self.cxpm(&self.root, &["init", name]));
        let dir = self.root.join(name);
        fs::write(dir.join("src/main.cpp"), main_cpp).unwrap();
        dir
    }

    /// Write `index/<name>.toml`.
    pub fn publish(&self, name: &str, toml: &str) {
        fs::write(self.index.join(format!("{name}.toml")), toml).unwrap();
    }

    /// mathlib 1.0.0 and 2.0.0 (2.0.0 adds 1000 to every result),
    /// calclib 1.0.0 (needs mathlib ^1), greet 1.0.0 (git + rev).
    pub fn standard_index(&self) {
        let (url, sha) = (&self.mathlib_url, &self.mathlib_sha);
        self.publish(
            "mathlib",
            &format!(
                "name = \"mathlib\"\ndescription = \"Adds numbers\"\n\
                 cmake-package = \"mathlib\"\ncmake-targets = [\"mathlib::mathlib\"]\n\n\
                 [[version]]\nversion = \"1.0.0\"\nurl = \"{url}\"\nsha256 = \"{sha}\"\n\n\
                 [[version]]\nversion = \"2.0.0\"\nurl = \"{url}\"\nsha256 = \"{sha}\"\n\
                 cmake-args = [\"-DMATHLIB_OFFSET=1000\"]\n"
            ),
        );
        self.publish(
            "calclib",
            &format!(
                "name = \"calclib\"\ndescription = \"Describes sums\"\n\n\
                 [[version]]\nversion = \"1.0.0\"\nurl = \"{}\"\nsha256 = \"{}\"\n\
                 dependencies = {{ mathlib = \"^1\" }}\n",
                self.calclib_url, self.calclib_sha
            ),
        );
        self.publish(
            "greet",
            &format!(
                "name = \"greet\"\ndescription = \"Says hello\"\n\n\
                 [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\n",
                slash(&self.greet_git),
                self.greet_rev
            ),
        );
    }

    pub fn cxpm(&self, dir: &Path, args: &[&str]) -> Output {
        cxpm_with_env(
            dir,
            &[("CXPM_HOME", &self.home), ("CXPM_REGISTRY", &self.index)],
            args,
        )
    }
}

/// Pack `tests/fixtures/deps/<name>` as `<name>-1.0.tar.gz`; returns (path, file:// url, sha256).
fn tarball(root: &Path, deps: &Path, name: &str) -> (PathBuf, String, String) {
    let pkgs = root.join("upstream/pkgs");
    copy_dir(&deps.join(name), &pkgs.join(format!("{name}-1.0")));
    let archive = root.join(format!("upstream/{name}-1.0.tar.gz"));
    let ok = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&pkgs)
        .arg(format!("{name}-1.0"))
        .status()
        .unwrap()
        .success();
    assert!(ok, "tar failed");
    let sha = cxpm_fetch::sha256_file(&archive).unwrap();
    let url = file_url(&archive);
    (archive, url, sha)
}
