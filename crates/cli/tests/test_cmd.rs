//! `cxpm test`: discovering, building and running test programs.

mod common;

use common::*;
use std::fs;
use std::path::Path;

const ADD_TEST: &str =
    "#include \"mathlib/math.hpp\"\nint main() { return mathlib::add(2, 3) == 5 ? 0 : 1; }\n";
const MUL_TEST: &str =
    "#include \"mathlib/math.hpp\"\nint main() { return mathlib::mul(4, 5) == 20 ? 0 : 1; }\n";

/// lib_and_bin plus tests/add.cpp and tests/mul.cpp.
fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, dir) = fixture("lib_and_bin");
    write(&dir, "tests/add.cpp", ADD_TEST);
    write(&dir, "tests/mul.cpp", MUL_TEST);
    (tmp, dir)
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn every_tests_file_is_a_test_program() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = project();
    let o = cxpm(&dir, &["test"]);
    assert_ok(&o);
    let err = stderr(&o);
    assert!(
        err.contains("PASS add") && err.contains("PASS mul"),
        "{err}"
    );
    assert!(err.contains("2 passed, 0 failed"), "{err}");
}

/// Existing code (`cxpm init` found `include/` and `libs/`): tests in
/// tests/ find the same headers as the program.
#[test]
fn tests_find_the_programs_headers() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("game");
    write(
        &dir,
        "include/util.h",
        "#pragma once\ninline int twice(int x) { return 2 * x; }\n",
    );
    write(
        &dir,
        "libs/jsonish/jsonish.hpp",
        "#pragma once\ninline const char* empty() { return \"{}\"; }\n",
    );
    write(
        &dir,
        "main.cpp",
        "#include \"util.h\"\n#include \"jsonish.hpp\"\nint main() { return twice(0) + empty()[2]; }\n",
    );
    assert_ok(&cxpm(&dir, &["init"]));
    write(
        &dir,
        "tests/util.cpp",
        "#include \"util.h\"\n#include \"jsonish.hpp\"\n\
         int main() { return twice(2) == 4 && empty()[0] == '{' ? 0 : 1; }\n",
    );
    let o = cxpm(&dir, &["test"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("PASS util"), "{}", stderr(&o));
}

#[test]
fn build_does_not_build_tests() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = project();
    assert_ok(&cxpm(&dir, &["build"]));
    assert!(dir.join(exe("build/debug/calc")).is_file());
    assert!(!dir.join("build/debug/tests").exists());
}

#[test]
fn failing_tests_show_their_output_and_fail_the_command() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = project();
    write(
        &dir,
        "tests/broken.cpp",
        "#include <cstdio>\nint main() { std::puts(\"expected 3, got 4\"); return 1; }\n",
    );
    let o = cxpm(&dir, &["test"]);
    assert_fails_with(&o, "failing tests: broken");
    let err = stderr(&o);
    assert!(err.contains("FAIL broken"), "{err}");
    assert!(err.contains("expected 3, got 4"), "{err}");
    assert!(err.contains("2 passed, 1 failed"), "{err}");
}

#[test]
fn filter_selects_tests_by_name() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = project();
    let o = cxpm(&dir, &["test", "mul"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("1 passed, 0 failed"), "{}", stderr(&o));
    assert_fails_with(&cxpm(&dir, &["test", "nope"]), "no tests match `nope`");
}

#[test]
fn explicit_test_targets_replace_discovery() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = project();
    let manifest = dir.join("cxpm.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("\n[targets.unit]\ntype = \"test\"\nsources = [\"tests/add.cpp\"]\n");
    fs::write(&manifest, text).unwrap();
    let o = cxpm(&dir, &["test"]);
    assert_ok(&o);
    let err = stderr(&o);
    assert!(err.contains("PASS unit") && !err.contains("mul"), "{err}");
}

#[test]
fn no_tests_explains_where_to_put_them() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    assert_fails_with(&cxpm(&dir, &["test"]), "Put test programs in tests/*.cpp");
}

#[test]
fn dev_dependencies_are_available_to_tests() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", "int main() {}\n");
    write(
        &app,
        "tests/greeting.cpp",
        "#include \"greet/greet.hpp\"\nint main() { return greet::hello(\"x\") == \"Hello, x!\" ? 0 : 1; }\n",
    );
    let o = w.cxpm(&app, &["add", "--dev", "greet"]);
    assert_ok(&o);
    let manifest = fs::read_to_string(app.join("cxpm.toml")).unwrap();
    assert!(
        manifest.contains("[dev-dependencies]\ngreet = \"1.0.0\""),
        "{manifest}"
    );
    let o = w.cxpm(&app, &["test"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("PASS greeting"), "{}", stderr(&o));
}

#[test]
fn cmake_projects_run_ctest() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("cmake_app");
    let lists = app.join("CMakeLists.txt");
    let mut text = fs::read_to_string(&lists).unwrap();
    text.push_str("enable_testing()\nadd_test(NAME runs COMMAND cmake_app)\n");
    fs::write(&lists, text).unwrap();
    let o = w.cxpm(&app, &["test"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("100% tests passed"), "{}", stdout(&o));
}

#[test]
fn fmt_formats_files_and_check_reports_unformatted_ones() {
    if !have(&["clang-format"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    write(
        &dir,
        "src/main.cpp",
        "#include <cstdio>\nint main(){std::puts(\"hi\");return 0;}\n",
    );
    write(&dir, "build/generated.cpp", "int   x;\n");

    assert_fails_with(
        &cxpm(&dir, &["fmt", "--check"]),
        "run `cxpm fmt` to fix them",
    );

    let o = cxpm(&dir, &["fmt"]);
    assert_ok(&o);
    assert!(
        stderr(&o).contains("Formatted 1 of 1 files"),
        "{}",
        stderr(&o)
    );
    let main = fs::read_to_string(dir.join("src/main.cpp")).unwrap();
    assert!(main.contains("int main() {"), "{main}");
    assert_eq!(
        fs::read_to_string(dir.join("build/generated.cpp")).unwrap(),
        "int   x;\n"
    );

    let o = cxpm(&dir, &["fmt", "--check"]);
    assert_ok(&o);
    assert!(
        stderr(&o).contains("1 files are formatted"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn exported_cmake_project_builds_and_tests_with_plain_cmake() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"mathlib/math.hpp\"\n#include \"util/twice.hpp\"\n\
         #include \"textlib/text.hpp\"\n\
         int main() { std::cout << util::twice(mathlib::add(2, 3)) << ' ' \
         << textlib::shout(\"cmake\") << '\\n'; }\n",
    );
    write(
        &app,
        "lib/include/util/twice.hpp",
        "#pragma once\nnamespace util { int twice(int x); }\n",
    );
    write(
        &app,
        "lib/twice.cpp",
        "#include \"util/twice.hpp\"\nnamespace util { int twice(int x) { return 2 * x; } }\n",
    );
    write(
        &app,
        "tests/twice.cpp",
        "#include \"util/twice.hpp\"\nint main() { return util::twice(4) == 8 ? 0 : 1; }\n",
    );
    let manifest = app.join("cxpm.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str(
        "\n[targets.util]\ntype = \"lib\"\nsources = [\"lib/*.cpp\"]\ninclude = [\"lib/include\"]\n\n\
         [targets.app]\ntype = \"bin\"\n",
    );
    fs::write(&manifest, text).unwrap();
    assert_ok(&w.cxpm(&app, &["add", "mathlib@1"]));
    // A cxpm library (from git) that needs a header-only library.
    let textlib = slash(&w.textlib_git);
    assert_ok(&w.cxpm(&app, &["add", "textlib", "--git", &textlib]));
    assert_ok(&w.cxpm(&app, &["test"]));

    let o = w.cxpm(&app, &["export", "cmake"]);
    assert_ok(&o);
    let lists = fs::read_to_string(app.join("CMakeLists.txt")).unwrap();
    assert!(lists.contains("find_package(mathlib REQUIRED)"), "{lists}");
    assert!(
        lists.contains("find_package(textlib REQUIRED CONFIG)"),
        "{lists}"
    );
    assert!(lists.contains("textlib::textlib"), "{lists}");
    assert!(!lists.contains("TODO"), "{lists}");
    assert!(
        // textlib (from git) is only in cxpm's folder.
        stderr(&o).contains("Without cxpm, install them"),
        "{}",
        stderr(&o)
    );
    let prefix = stdout(&o)
        .split("-DCMAKE_PREFIX_PATH=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("export prints the prefix path")
        .to_string();

    // From here on, no cxpm: plain CMake and ctest.
    let run = |cmd: &mut std::process::Command| {
        let out = cmd
            .current_dir(&app)
            .env("CXPM_HOME", &w.home)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{cmd:?}\n{}{}",
            stdout(&out),
            stderr(&out)
        );
        stdout(&out)
    };
    run(std::process::Command::new("cmake")
        .args(["-S", ".", "-B", "build-cmake", "-G", "Ninja"])
        .arg(format!("-DCMAKE_PREFIX_PATH={prefix}")));
    run(std::process::Command::new("cmake").args(["--build", "build-cmake"]));
    assert_eq!(
        run(&mut std::process::Command::new(
            app.join(exe("build-cmake/app"))
        )),
        "10 HELLO, CMAKE!\n"
    );
    let ctest = run(std::process::Command::new("ctest").args(["--test-dir", "build-cmake"]));
    assert!(ctest.contains("100% tests passed"), "{ctest}");

    assert_fails_with(&w.cxpm(&app, &["export", "cmake"]), "already exists");
}

/// An exported project's libraries come from the system, cxpm's folder or a
/// download, whichever has them first: plain `cmake ..` needs no arguments.
#[test]
fn exported_cmake_project_finds_or_downloads_its_libraries() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    // A CMake library, a header-only one, and one compiled from its sources.
    let onefile = w.root.join("upstream/onefile");
    write(&onefile, "onefile.h", "int onefile(void);\n");
    write(
        &onefile,
        "onefile.c",
        "#include \"onefile.h\"\nint onefile(void) { return 7; }\n",
    );
    git_init_commit(&onefile);
    w.publish(
        "onefile",
        &format!(
            "name = \"onefile\"\n\n[[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\n\
             sources = [\"*.c\"]\n",
            slash(&onefile),
            git(&onefile, &["rev-parse", "HEAD"])
        ),
    );
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"mathlib/math.hpp\"\n#include \"greet/greet.hpp\"\n\
         extern \"C\" {\n#include \"onefile.h\"\n}\n\
         int main() { std::cout << mathlib::add(2, 3) << ' ' << onefile() << '\\n'; }\n",
    );
    assert_ok(&w.cxpm(&app, &["add", "mathlib@2", "greet", "onefile"]));
    let o = w.cxpm(&app, &["export", "cmake"]);
    assert_ok(&o);
    assert!(!stdout(&o).contains("CMAKE_PREFIX_PATH"), "{}", stdout(&o));
    let lists = fs::read_to_string(app.join("CMakeLists.txt")).unwrap();
    assert!(!lists.contains(&slash(&w.home)), "{lists}");

    // CMake's per-user package registry names a broken build folder: ignored.
    let user = w.root.join("user");
    let stale = w.root.join("stale");
    write(
        &stale,
        "mathlib-config.cmake",
        "include(${CMAKE_CURRENT_LIST_DIR}/gone.cmake)\n",
    );
    write(
        &stale,
        "mathlib-config-version.cmake",
        "set(PACKAGE_VERSION 2.0.0)\nset(PACKAGE_VERSION_COMPATIBLE TRUE)\n",
    );
    write(
        &user.join(".cmake/packages/mathlib"),
        "stale",
        &format!("{}\n", slash(&stale)),
    );

    // Configure (twice: nothing may change), build and run.
    let build = |dir: &str, home: &Path, prefix: &str, from: &str| -> String {
        let run = |cmd: &mut std::process::Command| {
            let out = cmd
                .current_dir(&app)
                .env("CXPM_HOME", home)
                .env("HOME", &user)
                .output()
                .unwrap();
            let text = format!("{}{}", stdout(&out), stderr(&out));
            assert!(out.status.success(), "{dir}: {cmd:?}\n{text}");
            text
        };
        let configure = || {
            run(std::process::Command::new("cmake")
                .args(["-S", ".", "-B", dir, "-G", "Ninja"])
                .arg(format!("-DCMAKE_PREFIX_PATH={prefix}")))
        };
        let first = configure();
        assert!(first.contains(from), "{dir}: {first}");
        let again = configure();
        assert!(!again.contains("downloading"), "{dir}: {again}");
        run(std::process::Command::new("cmake").args(["--build", dir]));
        run(&mut std::process::Command::new(
            app.join(exe(&format!("{dir}/app"))),
        ))
    };
    let nowhere = w.root.join("no-cxpm");
    assert_eq!(
        build("b-store", &w.home, "", "mathlib: using cxpm's"),
        "1005 7\n"
    );
    assert_eq!(
        build("b-download", &nowhere, "", "mathlib: downloading 2.0.0"),
        "1005 7\n"
    );

    // "System" copies: one that says it is 2.1, one that is too old.
    let built = slash(&app.join("b-download/cxpm/mathlib-2.0.0/prefix"));
    for (version, from) in [
        ("2.1.0", "mathlib: using this system's"),
        ("1.9.0", "mathlib: downloading 2.0.0"),
    ] {
        let system = w.root.join(format!("system-{version}"));
        copy_dir(Path::new(&built), &system);
        let config = system.join("lib/cmake/mathlib");
        write(
            &config,
            "mathlib-config-version.cmake",
            &format!(
                "set(PACKAGE_VERSION {version})\n\
                 if(NOT PACKAGE_VERSION VERSION_LESS PACKAGE_FIND_VERSION)\n  \
                 set(PACKAGE_VERSION_COMPATIBLE TRUE)\nendif()\n"
            ),
        );
        fs::copy(
            config.join("mathlib-config-version.cmake"),
            config.join("mathlibConfigVersion.cmake"),
        )
        .unwrap();
        let out = build(&format!("b-{version}"), &nowhere, &slash(&system), from);
        assert_eq!(out, "1005 7\n");
    }

    // A download that isn't the locked file stops, and says which library.
    fs::write(
        app.join("CMakeLists.txt"),
        lists.replace("HASH SHA256=", "HASH SHA256=0"),
    )
    .unwrap();
    let o = std::process::Command::new("cmake")
        .args(["-S", ".", "-B", "b-bad", "-G", "Ninja"])
        .current_dir(&app)
        .env("CXPM_HOME", &nowhere)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("mathlib: could not download it, or its checksum is wrong"),
        "{}",
        stderr(&o)
    );
}
