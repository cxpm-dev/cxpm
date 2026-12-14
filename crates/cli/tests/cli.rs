//! End-to-end tests: run the real `cxpm` binary on fixture projects.
//!
//! Tests that compile C++ need `ninja`. Locally they are skipped when it is
//! missing; in CI (`CI` env var set) a missing tool is a failure.
//! Dependency tests live in `deps.rs`.

mod common;

use common::*;
use std::fs;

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
fn init_offers_an_existing_cmakelists() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("CMakeLists.txt"), "project(x)\n").unwrap();
    let o = cxpm_with_input(tmp.path(), &["init", "--name", "x"], "y\n");
    assert_ok(&o);
    assert!(
        stderr(&o).contains("Found a CMakeLists.txt"),
        "{}",
        stderr(&o)
    );
    let manifest = fs::read_to_string(tmp.path().join("cxpm.toml")).unwrap();
    assert!(manifest.contains("backend = \"cmake\""), "{manifest}");
    assert!(!tmp.path().join("src").exists());
}

#[test]
fn init_can_ignore_an_existing_cmakelists() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("CMakeLists.txt"), "project(x)\n").unwrap();
    let o = cxpm_with_input(tmp.path(), &["init", "--name", "x"], "n\n");
    assert_ok(&o);
    let manifest = fs::read_to_string(tmp.path().join("cxpm.toml")).unwrap();
    assert!(manifest.contains("backend = \"native\""), "{manifest}");
    assert!(tmp.path().join("src/main.cpp").is_file());
}

#[test]
fn init_uses_cmakelists_without_input() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("CMakeLists.txt"), "project(x)\n").unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "--name", "x"]));
    let manifest = fs::read_to_string(tmp.path().join("cxpm.toml")).unwrap();
    assert!(manifest.contains("backend = \"cmake\""), "{manifest}");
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
fn cmake_backend_without_cmakelists_explains_itself() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("cxpm.toml"),
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let o = cxpm(tmp.path(), &["build"]);
    assert_fails_with(&o, "backend = \"native\"");
}

// ---------------------------------------------------------- needs ninja + c++

#[test]
fn init_then_run() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "fresh"]));
    let o = cxpm(&tmp.path().join("fresh"), &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm!\n");
}

/// A project from `cxpm init` that later gets an `include/` folder: the
/// headers there are found by the program and the editor.
#[test]
fn include_folder_is_used_without_targets() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "app"]));
    let dir = tmp.path().join("app");
    fs::create_dir_all(dir.join("include")).unwrap();
    fs::write(
        dir.join("include/util.h"),
        "#pragma once\nint twice(int x);\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/util.cpp"),
        "#include \"util.h\"\nint twice(int x) { return 2 * x; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/main.cpp"),
        "#include <iostream>\n#include \"util.h\"\nint main() { std::cout << twice(21) << '\\n'; }\n",
    )
    .unwrap();
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "42\n");
    let db = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    assert!(db.contains("\"-Iinclude\""), "{db}");
}

#[test]
fn hello_runs_with_program_args() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    let o = cxpm(&dir, &["run", "--", "a", "b c"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm! a b c\n");
}

#[test]
fn run_works_from_a_subdirectory() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    let o = cxpm(&dir.join("src"), &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello from cxpm!\n");
}

#[test]
fn release_builds_into_release_dir() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build", "--release"]));
    assert!(dir.join(exe("build/release/hello")).is_file());
    assert!(!dir.join("build/debug").exists());
}

#[test]
fn second_build_does_no_work() {
    if !have(&["ninja"]) {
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
    if !have(&["ninja"]) {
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
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    let o = cxpm(&dir, &["run", "calc"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "2 + 3 = 5\n4 * 5 = 20\n");
    assert!(dir.join("build/debug/libmathlib.a").is_file());
}

#[test]
fn editing_a_library_rebuilds_its_archive() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    assert_ok(&cxpm(&dir, &["build"]));
    let lib = dir.join("lib/math.cpp");
    let text = fs::read_to_string(&lib)
        .unwrap()
        .replace("return a + b;", "return a + b + 1;");
    fs::write(&lib, text).unwrap();
    let o = cxpm(&dir, &["run", "calc"]);
    assert_ok(&o);
    assert!(stdout(&o).starts_with("2 + 3 = 6\n"), "{}", stdout(&o));
}

#[test]
fn compile_commands_json_is_written() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("lib_and_bin");
    assert_ok(&cxpm(&dir, &["build"]));
    let text = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    let db: serde_json::Value = serde_json::from_str(&text).unwrap();
    let files: Vec<String> = db
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["file"].as_str().unwrap().replace('\\', "/"))
        .collect();
    assert_eq!(files, ["src/main.cpp", "lib/math.cpp"]); // targets sorted by name: calc, mathlib
    let args = db[0]["arguments"].as_array().unwrap();
    assert!(args.iter().any(|a| a == "-Ilib/include"), "{args:?}");
    // MinGW: the compiler under its target name, so clangd finds MinGW's
    // headers (MSYS2 ships `x86_64-w64-mingw32-g++.exe` next to `g++.exe`).
    let compiler = args[0].as_str().unwrap();
    if mingw() && !compiler.contains("clang") {
        assert!(
            compiler.ends_with("/x86_64-w64-mingw32-g++.exe"),
            "{compiler}"
        );
    }
}

#[test]
fn backend_args_are_passed_through() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    assert_ok(&cxpm(&dir, &["build", "--", "-DCXPM_TEST_DEFINE=1"]));
    let text = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    assert!(text.contains("-DCXPM_TEST_DEFINE=1"), "{text}");
}

#[test]
fn compile_errors_fail_the_build() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    fs::write(dir.join("src/main.cpp"), "int main() { return }\n").unwrap();
    let o = cxpm(&dir, &["build"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("build failed"), "{}", stderr(&o));
}

#[test]
fn a_failed_build_names_the_library_an_include_needs() {
    if !have(&["ninja"]) {
        return;
    }
    let (_tmp, dir) = fixture("hello");
    fs::write(
        dir.join("src/main.cpp"),
        "#include <nameof.hpp>\nint main() { return 0; }\n",
    )
    .unwrap();
    let o = cxpm(&dir, &["build"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains(
            "hint: src/main.cpp includes <nameof.hpp>, from the nameof library: cxpm add nameof"
        ),
        "{}",
        stderr(&o)
    );
}

#[test]
fn run_a_single_file_without_a_project() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = tmp.path().join("work");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(
        dir.join("util.h"),
        "inline int twice(int x) { return 2 * x; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("hi.cpp"),
        "// cxpm: std=c++17\n#include <iostream>\n#include \"util.h\"\n\
         int main(int argc, char** argv) {\n\
             std::cout << (argc > 1 ? argv[1] : \"none\") << ' ' << twice(21) << '\\n';\n\
         #if __cplusplus == 201703L\n    std::cout << \"c++17\\n\";\n#endif\n}\n",
    )
    .unwrap();

    let o = cxpm_with_home(&dir, &home, &["run", "hi.cpp", "--", "arg"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "arg 42\nc++17\n");

    // The same file reached another way uses the same hidden project.
    let o = cxpm_with_home(&dir.join("sub"), &home, &["run", "../hi.cpp"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "none 42\nc++17\n");
    assert_eq!(fs::read_dir(home.join("scripts")).unwrap().count(), 1);

    let o = cxpm_with_home(&dir, &home, &["run", "missing.cpp"]);
    assert_fails_with(&o, "missing.cpp");
}

#[test]
fn single_files_get_an_editor_database_next_to_them() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = tmp.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.cpp"), "// cxpm: std=c++17\nint main() {}\n").unwrap();
    fs::write(dir.join("b.cpp"), "int main() {}\n").unwrap();
    assert_ok(&cxpm_with_home(&dir, &home, &["run", "a.cpp"]));
    assert_ok(&cxpm_with_home(&dir, &home, &["run", "b.cpp"]));
    assert_ok(&cxpm_with_home(&dir, &home, &["run", "a.cpp"]));

    // One shared database: an entry per script, compiled with its own settings.
    let text = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    let db: serde_json::Value = serde_json::from_str(&text).unwrap();
    let entries = db.as_array().unwrap();
    assert_eq!(entries.len(), 2, "{text}");
    let entry = |name: &str| {
        entries
            .iter()
            .find(|e| e["file"].as_str().unwrap().ends_with(name))
            .unwrap_or_else(|| panic!("no {name} in {text}"))
    };
    let args = |name: &str| entry(name)["arguments"].to_string();
    assert!(args("a.cpp").contains("-std=c++17"), "{text}");
    assert!(!args("b.cpp").contains("-std=c++17"), "{text}");
    assert!(
        std::path::Path::new(entry("a.cpp")["file"].as_str().unwrap()).is_absolute(),
        "{text}"
    );

    // Another tool's database is never touched.
    let foreign = r#"[{"directory": "/x", "file": "a.cpp", "command": "c++ a.cpp"}]"#;
    fs::write(dir.join("compile_commands.json"), foreign).unwrap();
    assert_ok(&cxpm_with_home(&dir, &home, &["run", "a.cpp"]));
    assert_eq!(
        fs::read_to_string(dir.join("compile_commands.json")).unwrap(),
        foreign
    );

    // A script inside a project with its own database writes none (it would
    // hide the project's database from the editor).
    let project = tmp.path().join("project");
    fs::create_dir_all(project.join("build")).unwrap();
    fs::create_dir_all(project.join("tools")).unwrap();
    fs::write(project.join("build/compile_commands.json"), foreign).unwrap();
    fs::write(project.join("tools/gen.cpp"), "int main() {}\n").unwrap();
    assert_ok(&cxpm_with_home(&project, &home, &["run", "tools/gen.cpp"]));
    assert!(!project.join("tools/compile_commands.json").exists());
}

#[test]
fn run_watch_rebuilds_on_change_and_survives_errors() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("w");
    assert_ok(&cxpm(tmp.path(), &["init", "w"]));
    let main = dir.join("src/main.cpp");
    let program =
        |text: &str| format!("#include <iostream>\nint main() {{ std::cout << \"{text}\\n\"; }}\n");
    fs::write(&main, program("one")).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_cxpm"))
        .args(["run", "--watch"])
        .current_dir(&dir)
        .env("CXPM_HOME", tmp.path().join("home"))
        .env("CXPM_INDEX_URL", "")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (tx, rx) = mpsc::channel();
    let stdout = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    let next = || {
        rx.recv_timeout(Duration::from_secs(60))
            .expect("no output from the program")
    };

    assert_eq!(next(), "one");
    fs::write(&main, program("second")).unwrap();
    assert_eq!(next(), "second");
    // A compile error is reported, and the next fix is picked up.
    fs::write(&main, "int main() { this is not C++ }\n").unwrap();
    std::thread::sleep(Duration::from_secs(2));
    fs::write(&main, program("fixed!")).unwrap();
    assert_eq!(next(), "fixed!");

    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn debug_builds_catch_memory_bugs_and_warn() {
    if !have(&["ninja"]) || mingw() {
        return; // MinGW has no sanitizers; see mingw_programs_run_without_its_dlls
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("bug");
    assert_ok(&cxpm(tmp.path(), &["init", "bug"]));
    // Reads one past the end of a heap array, and has an unused variable.
    fs::write(
        dir.join("src/main.cpp"),
        "#include <cstdio>\nint main(int argc, char**) {\n  int unused = 1;\n  \
         int* a = new int[4]{};\n  std::printf(\"%d\\n\", a[argc + 3]);\n  delete[] a;\n}\n",
    )
    .unwrap();

    let o = cxpm(&dir, &["run"]);
    assert!(!o.status.success(), "the bug must be caught");
    assert!(stderr(&o).contains("AddressSanitizer"), "{}", stderr(&o));
    assert!(
        stderr(&o).contains("unused"),
        "warning expected: {}",
        stderr(&o)
    );

    // Release builds have no sanitizers.
    let o = cxpm(&dir, &["run", "--release"]);
    assert!(!stderr(&o).contains("AddressSanitizer"), "{}", stderr(&o));

    // `sanitize = false` turns them off in debug builds too.
    let manifest = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    fs::write(
        dir.join("cxpm.toml"),
        manifest.replace("sanitize = true", "sanitize = false"),
    )
    .unwrap();
    let o = cxpm(&dir, &["run"]);
    assert!(!stderr(&o).contains("AddressSanitizer"), "{}", stderr(&o));
}

#[test]
fn init_from_a_template() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["init", "my-lib", "--template", "lib"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("cxpm test"), "{}", stderr(&o));
    let dir = tmp.path().join("my-lib");
    for f in [
        "include/my-lib/my-lib.hpp",
        "src/my-lib.cpp",
        "tests/my_lib.cpp",
    ] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    assert!(!dir.join("src/main.cpp").exists());
    let manifest = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    assert!(manifest.contains("[targets.my-lib]"), "{manifest}");
    assert!(
        manifest.contains("[dev-dependencies]\ndoctest = \""),
        "{manifest}"
    );

    // A template means a new cxpm project: no CMakeLists.txt question.
    let cm = tmp.path().join("cm");
    fs::create_dir_all(&cm).unwrap();
    fs::write(cm.join("CMakeLists.txt"), "project(x)\n").unwrap();
    let o = cxpm(&cm, &["init", "-t", "cli"]);
    assert_ok(&o);
    assert!(!stderr(&o).contains("CMakeLists"), "{}", stderr(&o));
    let manifest = fs::read_to_string(cm.join("cxpm.toml")).unwrap();
    assert!(manifest.contains("backend = \"native\""), "{manifest}");
    assert!(
        manifest.contains("cli11 = \"") && manifest.contains("fmt = \""),
        "{manifest}"
    );
}

#[test]
fn doctor_reports_a_missing_compiler() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cxpm"));
    cmd.arg("doctor")
        .current_dir(tmp.path())
        .env("CXX", "no-such-compiler-xyz")
        .env("CXPM_INDEX_URL", "");
    let o = cmd.output().unwrap();
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(
        err.contains("MISSING   C++ compiler  `no-such-compiler-xyz` not found"),
        "{err}"
    );
    assert!(err.contains("ninja"), "{err}");
}

#[test]
fn doctor_passes_where_ci_has_every_tool() {
    if !have(&["ninja", "cmake", "git", "curl", "tar"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["doctor"]);
    assert_ok(&o);
    assert!(
        stderr(&o).contains("ok        C++ compiler"),
        "{}",
        stderr(&o)
    );
    // Sanitized debug builds work on every CI system, Windows included,
    // except MinGW, which has no sanitizers.
    if mingw() {
        assert!(
            stderr(&o).contains("not available with MinGW"),
            "{}",
            stderr(&o)
        );
    } else {
        assert!(
            stderr(&o).contains("ok        sanitizers"),
            "{}",
            stderr(&o)
        );
    }
}

#[test]
fn c_sources_are_compiled_as_c() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("mixed");
    assert_ok(&cxpm(tmp.path(), &["init", "mixed"]));
    fs::create_dir_all(dir.join("lib/include")).unwrap();
    // Valid C, invalid C++ (implicit void* conversion): proves the C compiler ran.
    fs::write(
        dir.join("lib/twice.c"),
        "#include <stdlib.h>\n#include \"twice.h\"\n\
         int twice(int x) { int *p = malloc(sizeof *p); *p = 2 * x; int r = *p; free(p); return r; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/include/twice.h"),
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint twice(int x);\n\
         #ifdef __cplusplus\n}\n#endif\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/main.cpp"),
        "#include <iostream>\n#include \"twice.h\"\nint main() { std::cout << twice(21) << '\\n'; }\n",
    )
    .unwrap();
    let manifest = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    fs::write(
        dir.join("cxpm.toml"),
        format!(
            "{manifest}\n[targets.twice]\ntype = \"lib\"\nsources = [\"lib/*.c\"]\n\
             include = [\"lib/include\"]\n\n[targets.mixed]\ntype = \"bin\"\n"
        ),
    )
    .unwrap();
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "42\n");
    assert!(stderr(&o).contains("CC lib/twice.c"), "{}", stderr(&o));
    // Editors see the C file compiled as C, without the C++ standard.
    let db = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    let entry = db
        .split("\"file\"")
        .find(|e| e.contains("twice.c"))
        .unwrap();
    assert!(!entry.contains("-std=c++"), "{db}");
}

#[test]
fn mingw_programs_run_without_its_dlls() {
    if !have(&["ninja"]) || !mingw() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("portable");
    assert_ok(&cxpm(tmp.path(), &["init", "portable"]));
    // Uses libstdc++ and threads (winpthread): DLLs a MinGW program needs
    // next to it unless they're linked in.
    fs::write(
        dir.join("src/main.cpp"),
        "#include <iostream>\n#include <string>\n#include <thread>\n\
         int main() { std::string s; std::thread t([&] { s = \"ok\"; }); t.join(); std::cout << s << '\\n'; }\n",
    )
    .unwrap();
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "ok\n");
    // Run it with a PATH that has no MinGW on it: it still starts.
    let exe = dir.join(exe("build/debug/portable"));
    let out = std::process::Command::new(&exe)
        .env("PATH", r"C:\Windows\System32;C:\Windows")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout(&out), "ok\n");
}

#[test]
fn doctor_json_lists_every_check() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let names: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"C++ compiler") && names.contains(&"cmake"),
        "{names:?}"
    );
    for c in v["checks"].as_array().unwrap() {
        let status = c["status"].as_str().unwrap();
        assert!(
            ["ok", "warn", "missing", "optional"].contains(&status),
            "{c}"
        );
    }
    assert_eq!(v["ready"].as_bool().unwrap(), o.status.success());
    assert!(v["install_optional"].is_array(), "{v}");
}

/// Old CMakeLists.txt files (tutorials from 2015) build with CMake 4: a
/// minimum below 3.5, in the project and in a subfolder.
#[test]
fn old_cmake_projects_build() {
    if !have(&["cmake", "ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("oldie");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.0)\nproject(oldie CXX)\n\
         add_subdirectory(lib)\nadd_executable(oldie main.cpp)\n\
         target_link_libraries(oldie old)\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/CMakeLists.txt"),
        "cmake_minimum_required(VERSION 2.8.12)\nproject(old CXX)\n\
         add_library(old old.cpp)\n",
    )
    .unwrap();
    fs::write(dir.join("lib/old.cpp"), "int old() { return 7; }\n").unwrap();
    fs::write(
        dir.join("main.cpp"),
        "#include <iostream>\nint old();\nint main() { std::cout << old() << '\\n'; }\n",
    )
    .unwrap();
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "7\n");
}

/// Built in VS Code's terminal: `.vscode/launch.json` debugs the program
/// cxpm just built (F5), with debug info a debugger can use.
#[test]
fn vscode_gets_a_debug_setup() {
    if !have(&["ninja"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    assert_ok(&cxpm(tmp.path(), &["init", "fresh"]));
    let dir = tmp.path().join("fresh");
    assert_ok(&cxpm_with_env(
        &dir,
        &[("TERM_PROGRAM", std::path::Path::new("vscode"))],
        &["build"],
    ));
    let launch = fs::read_to_string(dir.join(".vscode/launch.json")).unwrap();
    assert!(dir.join(".vscode/tasks.json").is_file());
    let program = launch
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"program\": \"${workspaceFolder}/"))
        .unwrap()
        .trim_end_matches("\",");
    let program = dir.join(program);
    assert!(program.is_file(), "{launch}");

    // clang with the Visual Studio libraries: the debugger reads a .pdb.
    if cfg!(windows) && !mingw() {
        assert!(
            program.with_extension("pdb").is_file(),
            "no .pdb next to {}",
            program.display()
        );
    }
    // Where gdb is installed: a breakpoint in main stops in main.cpp.
    if cfg!(target_os = "linux")
        && std::process::Command::new("gdb")
            .arg("--version")
            .output()
            .is_ok()
    {
        let out = std::process::Command::new("gdb")
            .args(["-batch", "-ex", "break main", "-ex", "run", "-ex", "bt"])
            .arg(&program)
            .env("ASAN_OPTIONS", "detect_leaks=0")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("main.cpp"), "{text}");
    }
}
