//! Phase 1 gate: dependencies from git, tarballs and paths, the lockfile,
//! the shared store, and the CMake backend. Everything is local (git repos
//! and file:// tarballs in a temp dir), so no network is needed.

mod common;

use common::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TOOLS: &[&str] = &["ninja", "cmake", "git", "curl", "tar"];

/// A temp world: upstream "servers" (git repos, a tarball), a private store,
/// and a copy of an app fixture wired to them.
struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    greet_git: PathBuf,
    textlib_git: PathBuf,
    mathlib_tarball: PathBuf,
    mathlib_url: String,
    mathlib_sha: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let deps = fixtures_dir().join("deps");

        let greet_git = root.join("upstream/greet");
        copy_dir(&deps.join("greet"), &greet_git);
        git_init_commit(&greet_git);

        let textlib_git = root.join("upstream/textlib");
        copy_dir(&deps.join("textlib"), &textlib_git);
        fill(
            &textlib_git.join("cxpm.toml"),
            &[("GREET_GIT", greet_git.to_str().unwrap())],
        );
        git_init_commit(&textlib_git);

        let pkgs = root.join("upstream/pkgs");
        copy_dir(&deps.join("mathlib"), &pkgs.join("mathlib-1.0"));
        let mathlib_tarball = root.join("upstream/mathlib-1.0.tar.gz");
        let ok = Command::new("tar")
            .arg("-czf")
            .arg(&mathlib_tarball)
            .arg("-C")
            .arg(&pkgs)
            .arg("mathlib-1.0")
            .status()
            .unwrap()
            .success();
        assert!(ok, "tar failed");
        let mathlib_sha = cxpm_fetch::sha256_file(&mathlib_tarball).unwrap();
        let mathlib_url = format!("file://{}", mathlib_tarball.display());

        World {
            home: root.join("cxpm-home"),
            _tmp: tmp,
            root,
            greet_git,
            textlib_git,
            mathlib_tarball,
            mathlib_url,
            mathlib_sha,
        }
    }

    /// Copy an app fixture into the world and fill in the upstream locations.
    fn app(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        copy_dir(&fixtures_dir().join(name), &dir);
        fill(
            &dir.join("cxpm.toml"),
            &[
                ("TEXTLIB_GIT", self.textlib_git.to_str().unwrap()),
                ("GREET_GIT", self.greet_git.to_str().unwrap()),
                ("MATHLIB_URL", &self.mathlib_url),
                ("MATHLIB_SHA", &self.mathlib_sha),
            ],
        );
        dir
    }

    fn cxpm(&self, dir: &Path, args: &[&str]) -> std::process::Output {
        cxpm_with_home(dir, &self.home, args)
    }
}

fn append(path: &Path, text: &str) {
    let mut s = fs::read_to_string(path).unwrap();
    s.push_str(text);
    fs::write(path, s).unwrap();
}

#[test]
fn git_tarball_and_transitive_dependencies_build_and_run() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    // app -> textlib (cxpm, git) -> greet (header-only, git); app -> mathlib (cmake, tarball)
    assert_eq!(stdout(&o), "HELLO, CXPM! 2+3=5\n");
    let log = stderr(&o);
    assert!(log.contains("Downloaded textlib"), "{log}");
    assert!(log.contains("Downloaded greet"), "{log}");
    assert!(log.contains("Building mathlib (cmake)"), "{log}");

    let lock = fs::read_to_string(app.join("cxpm.lock")).unwrap();
    for name in ["greet", "mathlib", "textlib"] {
        assert!(lock.contains(&format!("name = \"{name}\"")), "{lock}");
    }
    assert!(
        lock.contains(&format!("pin = \"{}\"", w.mathlib_sha)),
        "{lock}"
    );
    assert!(
        lock.contains(&format!(
            "pin = \"{}\"",
            git(&w.greet_git, &["rev-parse", "HEAD"])
        )),
        "{lock}"
    );
}

#[test]
fn warm_store_needs_no_network_and_no_rebuilds() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    assert_ok(&w.cxpm(&app, &["build"]));
    let lock_before = fs::read_to_string(app.join("cxpm.lock")).unwrap();

    // Upstream disappears and the project's build dir is wiped.
    fs::remove_dir_all(&w.greet_git).unwrap();
    fs::remove_dir_all(&w.textlib_git).unwrap();
    fs::remove_file(&w.mathlib_tarball).unwrap();
    fs::remove_dir_all(app.join("build")).unwrap();

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "HELLO, CXPM! 2+3=5\n");
    let log = stderr(&o);
    assert!(!log.contains("Downloaded"), "{log}");
    assert!(
        !log.contains("Building mathlib"),
        "cmake dep comes from the store: {log}"
    );
    assert_eq!(
        fs::read_to_string(app.join("cxpm.lock")).unwrap(),
        lock_before
    );
}

#[test]
fn second_project_reuses_the_shared_store() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let first = w.app("app_with_deps");
    assert_ok(&w.cxpm(&first, &["build"]));

    let second = w.root.join("second");
    copy_dir(&first, &second);
    fs::remove_dir_all(second.join("build")).unwrap();
    fs::remove_file(second.join("cxpm.lock")).unwrap();

    let o = w.cxpm(&second, &["run"]);
    assert_ok(&o);
    let log = stderr(&o);
    assert!(
        !log.contains("Building mathlib"),
        "same config, same store build: {log}"
    );
}

#[test]
fn lockfile_pins_versions_until_update() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    assert_ok(&w.cxpm(&app, &["build"]));

    // Upstream greet changes after the lockfile was written.
    let header = w.greet_git.join("include/greet/greet.hpp");
    let text = fs::read_to_string(&header).unwrap().replace("Hello", "Hi");
    fs::write(&header, text).unwrap();
    git(&w.greet_git, &["commit", "-q", "-am", "say hi"]);

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "HELLO, CXPM! 2+3=5\n", "locked version is kept");

    assert_ok(&w.cxpm(&app, &["update"]));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(
        stdout(&o),
        "HI, CXPM! 2+3=5\n",
        "update moved to the new commit"
    );
}

#[test]
fn wrong_checksum_fails_clearly() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    let manifest = app.join("cxpm.toml");
    let text = fs::read_to_string(&manifest)
        .unwrap()
        .replace(&w.mathlib_sha, &"0".repeat(64));
    fs::write(&manifest, text).unwrap();

    let o = w.cxpm(&app, &["build"]);
    assert_fails_with(&o, "mathlib: checksum mismatch");
    assert!(stderr(&o).contains(&w.mathlib_sha), "shows the actual hash");
}

#[test]
fn conflicting_sources_fail_clearly() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    let greet = w.greet_git.display();
    append(
        &app.join("cxpm.toml"),
        &format!("greet = {{ git = \"{greet}\", branch = \"main\" }}\n"),
    );
    let o = w.cxpm(&app, &["build"]);
    assert_fails_with(&o, "`greet` is requested with two different sources");
    assert!(
        stderr(&o).contains("textlib:"),
        "names who asked: {}",
        stderr(&o)
    );
}

#[test]
fn path_dependencies_are_relative_in_the_lockfile() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let (_tmp, app) = fixture("hello");
    copy_dir(&fixtures_dir().join("deps/greet"), &app.join("../greet"));
    append(
        &app.join("cxpm.toml"),
        "\n[dependencies]\ngreet = { path = \"../greet\" }\n",
    );
    fs::write(
        app.join("src/main.cpp"),
        "#include <iostream>\n#include \"greet/greet.hpp\"\nint main() { std::cout << greet::hello(\"path\") << '\\n'; }\n",
    )
    .unwrap();

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello, path!\n");
    let lock = fs::read_to_string(app.join("cxpm.lock")).unwrap();
    assert!(lock.contains("source = \"path+../greet\""), "{lock}");
}

#[test]
fn cmake_project_finds_cmake_dependencies() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("cmake_app");
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "cmake: 2+3=5\n");
    assert!(app.join("compile_commands.json").is_file());
}

#[test]
fn cmake_project_rejects_non_cmake_dependencies() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("cmake_app");
    let textlib = w.textlib_git.display();
    append(
        &app.join("cxpm.toml"),
        &format!("textlib = {{ git = \"{textlib}\" }}\n"),
    );
    let o = w.cxpm(&app, &["build"]);
    assert_fails_with(&o, "only use CMake-based dependencies");
    assert!(
        stderr(&o).contains("greet, textlib") || stderr(&o).contains("textlib"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn cmake_args_reach_the_dependency_build() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    assert_ok(&w.cxpm(&app, &["build"]));

    let manifest = app.join("cxpm.toml");
    let sha_entry = format!("sha256 = \"{}\" }}", w.mathlib_sha);
    let text = fs::read_to_string(&manifest).unwrap().replace(
        &sha_entry,
        &format!(
            "sha256 = \"{}\", cmake-args = [\"-DMATHLIB_OFFSET=100\"] }}",
            w.mathlib_sha
        ),
    );
    fs::write(&manifest, text).unwrap();

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "HELLO, CXPM! 2+3=105\n");
    let log = stderr(&o);
    assert!(
        log.contains("Building mathlib (cmake)"),
        "new args, new build: {log}"
    );
    assert!(
        !log.contains("Downloaded"),
        "same source, no download: {log}"
    );
}

#[test]
fn install_prepares_dependencies_without_building_the_project() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    let o = w.cxpm(&app, &["install"]);
    assert_ok(&o);
    assert!(
        stderr(&o).contains("2 direct dependencies ready"),
        "{}",
        stderr(&o)
    );
    assert!(app.join("cxpm.lock").is_file());
    assert!(!app.join("build/debug/app").exists());
}
