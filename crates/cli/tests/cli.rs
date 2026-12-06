//! End-to-end tests: run the real `cxpm` binary on fixture projects.
//!
//! Tests that compile C++ need `ninja`. Locally they are skipped when it is
//! missing; in CI (`CI` env var set) a missing ninja is a failure.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn cxpm(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cxpm"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to run cxpm")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[track_caller]
fn assert_ok(o: &Output) {
    assert!(
        o.status.success(),
        "cxpm failed\n--- stdout\n{}\n--- stderr\n{}",
        stdout(o),
        stderr(o)
    );
}

fn have_ninja() -> bool {
    let found = Command::new("ninja").arg("--version").output().is_ok();
    if !found && std::env::var_os("CI").is_some() {
        panic!("ninja is required in CI");
    }
    if !found {
        eprintln!("skipping: ninja not installed");
    }
    found
}

/// Copy a fixture from `tests/fixtures/<name>` into a fresh temp dir.
fn fixture(name: &str) -> (tempfile::TempDir, PathBuf) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    let tmp = tempfile::tempdir().unwrap();
    let dst = tmp.path().join(name);
    copy_dir(&src, &dst);
    (tmp, dst)
}

fn copy_dir(src: &Path, dst: &Path) {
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

// ---------------------------------------------------------- no compiler needed

#[test]
fn init_creates_project() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["init", "myapp"]);
    assert_ok(&o);
    let dir = tmp.path().join("myapp");
    let manifest = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    assert!(manifest.contains("name = \"myapp\""), "{manifest}");
    assert!(manifest.contains("backend = \"native\""), "{manifest}");
    assert!(dir.join("src/main.cpp").is_file());
    assert!(dir.join(".gitignore").is_file());
}

#[test]
fn init_refuses_existing_project() {
    let tmp = tempfile::tempdir().unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "p"]));
    let o = cxpm(tmp.path(), &["init", "p"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("already exists"), "{}", stderr(&o));
}

#[test]
fn init_rejects_bad_name() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["init", "p", "--name", "bad name"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("not a valid package name"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn build_outside_a_project_explains_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["build"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("cxpm init"), "{}", stderr(&o));
}

#[test]
fn default_cmake_backend_is_not_ready_yet() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("cxpm.toml"),
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let o = cxpm(tmp.path(), &["build"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--backend native"), "{}", stderr(&o));
}

#[test]
fn dependencies_are_not_ready_yet() {
    let (_tmp, dir) = fixture("hello");
    let manifest = dir.join("cxpm.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("\n[dependencies]\nfmt = \"^11\"\n");
    fs::write(&manifest, text).unwrap();
    let o = cxpm(&dir, &["build"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("Phase 1"), "{}", stderr(&o));
}

// ---------------------------------------------------------- needs ninja + c++

#[test]
fn init_then_run() {
    if !have_ninja() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "fresh"]));
    let o = cxpm(&tmp.path().join("fresh"), &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm!\n");
}

#[test]
fn hello_runs_with_program_args() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    let o = cxpm(&dir, &["run", "--", "a", "b c"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm! a b c\n");
}

#[test]
fn run_works_from_a_subdirectory() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    let o = cxpm(&dir.join("src"), &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm!\n");
}

#[test]
fn release_builds_into_release_dir() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build", "--release"]));
    assert!(dir.join("build/release/hello").is_file());
    assert!(!dir.join("build/debug").exists());
}

#[test]
fn second_build_does_no_work() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build"]));
    let o = cxpm(&dir, &["build"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("no work to do"), "{}", stderr(&o));
}

#[test]
fn editing_a_source_rebuilds() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build"]));
    let main = dir.join("src/main.cpp");
    let text = fs::read_to_string(&main).unwrap().replace("Hello", "Howdy");
    fs::write(&main, text).unwrap();
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Howdy from cxpm!\n");
}

#[test]
fn lib_and_bin_link_together() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    let o = cxpm(&dir, &["run", "calc"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "2 + 3 = 5\n4 * 5 = 20\n");
    assert!(dir.join("build/debug/libmathlib.a").is_file());
}

#[test]
fn compile_commands_json_is_written() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    assert_ok(&cxpm(&dir, &["build"]));
    let text = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    let db: serde_json::Value = serde_json::from_str(&text).unwrap();
    let files: Vec<&str> = db
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["src/main.cpp", "lib/math.cpp"]); // targets sorted by name: calc, mathlib
    let args = db[0]["arguments"].as_array().unwrap();
    assert!(args.iter().any(|a| a == "-Ilib/include"), "{args:?}");
}

#[test]
fn backend_args_are_passed_through() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build", "--", "-DCXPM_TEST_DEFINE=1"]));
    let text = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    assert!(text.contains("-DCXPM_TEST_DEFINE=1"), "{text}");
}

#[test]
fn compile_errors_fail_the_build() {
    if !have_ninja() {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    fs::write(dir.join("src/main.cpp"), "int main() { return }\n").unwrap();
    let o = cxpm(&dir, &["build"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("build failed"), "{}", stderr(&o));
}
