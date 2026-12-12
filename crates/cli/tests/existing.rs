//! `cxpm init` in folders that already have code but no build file: loose
//! `.cpp` files, `src/` + `include/`, and prebuilt libraries in `libs/`.

mod common;

use common::*;
use std::fs;
use std::path::Path;

const TOOLS: &[&str] = &["ninja"];

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn loose_files_and_an_include_folder() {
    if !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("game");
    write(
        &dir.join("include/player.h"),
        "#pragma once\nint score();\n",
    );
    write(
        &dir.join("player.cpp"),
        "#include \"player.h\"\nint score() { return 42; }\n",
    );
    write(
        &dir.join("main.cpp"),
        "#include <iostream>\n#include \"player.h\"\nint main() { std::cout << score() << '\\n'; }\n",
    );

    let o = cxpm(&dir, &["init"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("Found your code"), "{}", stderr(&o));
    assert!(!dir.join("src/main.cpp").exists(), "no template code added");
    let toml = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    assert!(toml.contains("sources = [\"*.cpp\"]"), "{toml}");
    assert!(toml.contains("include = [\"include\"]"), "{toml}");

    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "42\n");
}

/// Libraries shipped as source to compile along (Dear ImGui, glad), with
/// extras that must not be built (an example with its own `main`).
#[test]
fn library_sources_in_libs() {
    if !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    write(&dir.join("libs/ui/ui.h"), "#pragma once\nint ui_draw();\n");
    write(
        &dir.join("libs/ui/ui.cpp"),
        "#include \"ui.h\"\nint ui_draw() { return 40; }\n",
    );
    write(
        &dir.join("libs/ui/examples/demo/main.cpp"),
        "int main() { return 1; }\n",
    );
    write(
        &dir.join("libs/glad/include/glad/glad.h"),
        "#pragma once\n#ifdef __cplusplus\nextern \"C\"\n#endif\nint glad_load(void);\n",
    );
    write(
        &dir.join("libs/glad/src/glad.c"),
        "#include <glad/glad.h>\nint glad_load(void) { return 2; }\n",
    );
    write(
        &dir.join("src/main.cpp"),
        "#include <iostream>\n#include \"ui.h\"\n#include <glad/glad.h>\n\
         int main() { std::cout << ui_draw() + glad_load() << '\\n'; }\n",
    );

    assert_ok(&cxpm(&dir, &["init"]));
    let toml = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    assert!(
        toml.contains("sources = [\"src/**/*.cpp\", \"libs/glad/src/*.c\", \"libs/ui/*.cpp\"]"),
        "{toml}"
    );
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "42\n");
}

#[test]
fn prebuilt_library_in_libs() {
    if !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();

    // Make a prebuilt library with this compiler: a cxpm library project.
    let maker = tmp.path().join("maker");
    write(
        &maker.join("cxpm.toml"),
        "[package]\nname = \"maker\"\nversion = \"0.1.0\"\n\n[build]\nbackend = \"native\"\n\n\
         [targets.greet]\ntype = \"lib\"\nsources = [\"greet.cpp\"]\ninclude = [\"include\"]\n",
    );
    write(
        &maker.join("include/greet.h"),
        "#pragma once\n#include <string>\nstd::string greet(const std::string& who);\n",
    );
    write(
        &maker.join("greet.cpp"),
        "#include \"greet.h\"\nstd::string greet(const std::string& w) { return \"Hello, \" + w + \"!\"; }\n",
    );
    assert_ok(&cxpm(&maker, &["build", "--release"]));
    let built = maker.join("build/release/libgreet.a");
    assert!(built.is_file());

    // The program, with the library's files the way downloads ship them.
    let dir = tmp.path().join("app");
    // clang with Visual Studio's libraries links `.lib` files.
    let lib_name = if cfg!(windows) && !mingw() {
        "greet.lib"
    } else {
        "libgreet.a"
    };
    write(
        &dir.join("libs/greet/include/greet.h"),
        &fs::read_to_string(maker.join("include/greet.h")).unwrap(),
    );
    fs::create_dir_all(dir.join("libs/greet/lib")).unwrap();
    fs::copy(&built, dir.join("libs/greet/lib").join(lib_name)).unwrap();
    write(
        &dir.join("src/main.cpp"),
        "#include <iostream>\n#include \"greet.h\"\nint main() { std::cout << greet(\"app\") << '\\n'; }\n",
    );

    let o = cxpm(&dir, &["init"]);
    assert_ok(&o);
    let toml = fs::read_to_string(dir.join("cxpm.toml")).unwrap();
    assert!(
        toml.contains(&format!("link = [\"libs/greet/lib/{lib_name}\"]")),
        "{toml}"
    );
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello, app!\n");

    // A missing file in `link` says which.
    let toml = toml.replace(lib_name, "nope.a");
    fs::write(dir.join("cxpm.toml"), toml).unwrap();
    let o = cxpm(&dir, &["build"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("libs/greet/lib/nope.a, which doesn't exist"),
        "{}",
        stderr(&o)
    );
}

/// Linux/macOS: a shared library with its own name inside (SONAME), as
/// downloads ship them. The program starts without LD_LIBRARY_PATH.
#[test]
fn shared_library_in_libs_is_found_at_run_time() {
    if cfg!(windows) || !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    let cxx = std::env::var("CXX").unwrap_or_else(|_| "c++".into());
    let lib = dir.join("libs/greet");
    write(
        &lib.join("include/greet.h"),
        "#pragma once\nint answer();\n",
    );
    write(
        &tmp.path().join("greet.cpp"),
        "int answer() { return 7; }\n",
    );
    fs::create_dir_all(lib.join("lib")).unwrap();
    let (file, name_flag) = if cfg!(target_os = "macos") {
        ("libgreet.dylib", "-Wl,-install_name,@rpath/libgreet.dylib")
    } else {
        ("libgreet.so", "-Wl,-soname,libgreet.so.1")
    };
    let status = std::process::Command::new(&cxx)
        .args(["-shared", "-fPIC", name_flag])
        .arg(tmp.path().join("greet.cpp"))
        .arg("-o")
        .arg(lib.join("lib").join(file))
        .status()
        .unwrap();
    assert!(status.success());
    if !cfg!(target_os = "macos") {
        // What the program asks for when it starts.
        fs::copy(lib.join("lib/libgreet.so"), lib.join("lib/libgreet.so.1")).unwrap();
    }
    write(
        &dir.join("main.cpp"),
        "#include <iostream>\n#include \"greet.h\"\nint main() { std::cout << answer() << '\\n'; }\n",
    );

    assert_ok(&cxpm(&dir, &["init"]));
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "7\n");

    // Also when started directly, from another folder.
    let o = std::process::Command::new(dir.join("build/debug/app"))
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "7\n");
}

/// MinGW: a DLL with its import library, as SDL/SFML downloads ship them
/// (`lib/` + `bin/`). The program starts without the DLL on PATH.
#[test]
fn mingw_dll_is_copied_next_to_the_program() {
    if !mingw() || !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    let cxx = std::env::var("CXX").unwrap_or_else(|_| "g++".into());
    let lib = dir.join("libs/greet");
    write(
        &lib.join("include/greet.h"),
        "#pragma once\nint answer();\n",
    );
    write(
        &tmp.path().join("greet.cpp"),
        "int answer() { return 7; }\n",
    );
    fs::create_dir_all(lib.join("bin")).unwrap();
    fs::create_dir_all(lib.join("lib")).unwrap();
    let status = std::process::Command::new(&cxx)
        .arg("-shared")
        .arg(tmp.path().join("greet.cpp"))
        .arg("-o")
        .arg(lib.join("bin/greet.dll"))
        .arg(format!(
            "-Wl,--out-implib,{}",
            slash(&lib.join("lib/libgreet.dll.a"))
        ))
        .status()
        .unwrap();
    assert!(status.success());
    write(
        &dir.join("main.cpp"),
        "#include <iostream>\n#include \"greet.h\"\nint main() { std::cout << answer() << '\\n'; }\n",
    );

    assert_ok(&cxpm(&dir, &["init"]));
    assert_ok(&cxpm(&dir, &["build"]));
    let exe = dir.join("build/debug/app.exe");
    assert!(dir.join("build/debug/greet.dll").is_file());
    // Run it directly, not through cxpm, with only Windows on PATH.
    let out = std::process::Command::new(&exe)
        .env("PATH", r"C:\Windows\System32;C:\Windows")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7");
}

/// Exercise folders: every file with a `main` is its own program.
#[test]
fn one_program_per_file_with_main() {
    if !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("exercises");
    write(&dir.join("util.h"), "#pragma once\nint twice(int);\n");
    write(
        &dir.join("util.cpp"),
        "int twice(int x) { return 2 * x; }\n",
    );
    write(
        &dir.join("ex1.cpp"),
        "#include <iostream>\n#include \"util.h\"\nint main() { std::cout << twice(1) << '\\n'; }\n",
    );
    write(
        &dir.join("ex2.cpp"),
        "#include <iostream>\n#include \"util.h\"\nint main() { std::cout << twice(2) << '\\n'; }\n",
    );
    let o = cxpm(&dir, &["run"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("pick one: cxpm run <ex1, ex2>"),
        "{}",
        stderr(&o)
    );
    let o = cxpm(&dir, &["run", "ex2"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "4\n");
}

/// A repo with its own build program (tsoding's `nob.c` style): cxpm compiles
/// and runs it, then runs the program it made.
#[test]
fn own_build_program_is_used() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("demo");
    write(
        &dir.join("main.c"),
        "#include <stdio.h>\nint main(void) { puts(\"made by nob\"); return 0; }\n",
    );
    write(&dir.join("out/.keep"), "");
    write(
        &dir.join("nob.c"),
        r#"#include <stdio.h>
#include <stdlib.h>
#ifdef _WIN32
#define EXE ".exe"
#else
#define EXE ""
#endif
int main(void) {
    char cmd[1024];
    snprintf(cmd, sizeof cmd, "%s -o out/demo" EXE " main.c", getenv("CC"));
    return system(cmd) != 0;
}
"#,
    );
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "made by nob\n");
    assert!(
        stderr(&o).contains("own build program (nob.c)"),
        "{}",
        stderr(&o)
    );
}

/// When the repo's own build fails, cxpm builds the sources itself.
#[test]
fn failing_own_build_falls_back_to_the_sources() {
    if !have(TOOLS) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("demo");
    write(
        &dir.join("main.c"),
        "#include <stdio.h>\nint main(void) { puts(\"built directly\"); return 0; }\n",
    );
    write(&dir.join("nob.c"), "int main(void) { return 1; }\n");
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "built directly\n");
    assert!(
        stderr(&o).contains("failed: building the sources directly instead"),
        "{}",
        stderr(&o)
    );
}

/// A Makefile project (make isn't on every Windows machine, so not there).
#[test]
fn makefile_is_used() {
    if cfg!(windows) || !have(&["make"]) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("demo");
    write(
        &dir.join("main.c"),
        "#include <stdio.h>\nint main(void) { puts(\"made by make\"); return 0; }\n",
    );
    write(
        &dir.join("Makefile"),
        "demo: main.c\n\t$(CC) -o demo main.c\n",
    );
    // A committed program is part of the repo, not something the build made.
    fs::create_dir_all(dir.join("tools")).unwrap();
    let tool = ["/bin/true", "/usr/bin/true"] // Linux, macOS
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .unwrap();
    fs::copy(tool, dir.join("tools/helper")).unwrap();
    git_init_commit(&dir);
    let o = cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "made by make\n");
    assert!(stderr(&o).contains("its Makefile"), "{}", stderr(&o));
}
