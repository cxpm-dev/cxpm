//! Phase 2 gate: the registry. A local index (`$CXPM_REGISTRY`) points at
//! fixture tarballs and git repos, so no network is needed.

mod common;

use common::*;
use std::fs;

const MATH_MAIN: &str = "#include <iostream>\n#include \"mathlib/math.hpp\"\n\
                         int main() { std::cout << mathlib::add(2, 3) << '\\n'; }\n";

fn read(path: &std::path::Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn add_picks_the_newest_version_and_runs() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", MATH_MAIN);

    let o = w.cxpm(&app, &["add", "mathlib"]);
    assert_ok(&o);
    assert!(stderr(&o).contains("Added mathlib 2.0.0"), "{}", stderr(&o));
    assert!(read(&app.join("cxpm.toml")).contains("mathlib = \"2.0.0\""));
    assert!(read(&app.join("cxpm.lock")).contains("source = \"registry+mathlib@2.0.0\""));

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(
        stdout(&o),
        "1005\n",
        "2.0.0 is built with its recipe's cmake-args"
    );
}

#[test]
fn version_requirements_select_older_versions() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", MATH_MAIN);
    assert_ok(&w.cxpm(&app, &["add", "mathlib@1"]));
    assert!(read(&app.join("cxpm.toml")).contains("mathlib = \"1\""));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "5\n");
}

#[test]
fn cmake_packages_find_each_other_and_pass_defines_via_pkg_config() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    // calclib needs mathlib ^1: the solver must skip mathlib 2.0.0.
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"calclib/calc.hpp\"\n\
         int main() { std::cout << calclib::describe(2, 3) << '\\n'; }\n",
    );
    assert_ok(&w.cxpm(&app, &["add", "calclib"]));
    let lock = read(&app.join("cxpm.lock"));
    assert!(lock.contains("registry+mathlib@1.0.0"), "{lock}");

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "2+3=5\n");
}

/// How often `name` was built, from cxpm's output.
fn builds(out: &str, name: &str) -> usize {
    out.matches(&format!("Building {name} (cmake)")).count()
}

/// mathlib and calclib (needs mathlib), plus copies of mathlib's recipe under
/// names that sort before and after them, which nothing depends on.
fn index_with_unrelated_libraries(w: &World) {
    w.standard_index();
    for name in ["aaa", "zzz"] {
        w.publish(
            name,
            &format!(
                "name = \"{name}\"\ndescription = \"Unrelated\"\n\n\
                 [[version]]\nversion = \"1.0.0\"\nurl = \"{}\"\nsha256 = \"{}\"\n",
                w.mathlib_url, w.mathlib_sha
            ),
        );
    }
}

#[test]
fn adding_a_library_does_not_rebuild_the_others() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    index_with_unrelated_libraries(&w);
    let app = w.new_project("app", "int main() {}\n");
    let o = w.cxpm(&app, &["add", "calclib"]);
    assert_ok(&o);
    assert_eq!(builds(&stderr(&o), "mathlib"), 1, "{}", stderr(&o));
    assert_eq!(builds(&stderr(&o), "calclib"), 1, "{}", stderr(&o));
    for name in ["aaa", "zzz"] {
        let o = w.cxpm(&app, &["add", name]);
        assert_ok(&o);
        let err = stderr(&o);
        assert_eq!(builds(&err, name), 1, "{err}");
        assert_eq!(err.matches("Building ").count(), 1, "only {name}: {err}");
    }
}

#[test]
fn two_projects_can_build_the_same_library_at_once() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let apps: Vec<_> = (0..4)
        .map(|i| {
            let app = w.new_project(&format!("app{i}"), "int main() {}\n");
            let path = app.join("cxpm.toml");
            let text = read(&path);
            assert!(text.contains("[dependencies]\n"), "{text}");
            let text = text.replace("[dependencies]\n", "[dependencies]\ncalclib = \"1\"\n");
            fs::write(&path, text).unwrap();
            app
        })
        .collect();
    let outputs: Vec<_> = std::thread::scope(|s| {
        let runs: Vec<_> = apps
            .iter()
            .map(|app| s.spawn(|| w.cxpm(app, &["install"])))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut all = String::new();
    for o in &outputs {
        assert_ok(o);
        all += &stderr(o);
    }
    assert_eq!(builds(&all, "mathlib"), 1, "{all}");
    assert_eq!(builds(&all, "calclib"), 1, "{all}");
}

#[test]
fn recipes_can_name_mirrors() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.publish(
        "mathlib",
        &format!(
            "name = \"mathlib\"\ndescription = \"Adds numbers\"\n\n\
             [[version]]\nversion = \"1.0.0\"\nurl = \"{0}.gone\"\nmirrors = [\"{0}\"]\n\
             sha256 = \"{1}\"\n",
            w.mathlib_url, w.mathlib_sha
        ),
    );
    let app = w.new_project("app", MATH_MAIN);
    assert_ok(&w.cxpm(&app, &["add", "mathlib"]));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "5\n");
}

#[test]
fn conflicts_are_explained_and_leave_the_manifest_alone() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", MATH_MAIN);
    assert_ok(&w.cxpm(&app, &["add", "mathlib@2"]));
    let before = read(&app.join("cxpm.toml"));

    let o = w.cxpm(&app, &["add", "calclib"]);
    assert_fails_with(&o, "no version of `mathlib` satisfies every requirement");
    let err = stderr(&o);
    assert!(err.contains("^2 (required by your project)"), "{err}");
    assert!(err.contains("^1 (required by calclib 1.0.0)"), "{err}");
    assert!(err.contains("cxpm.toml was left unchanged"), "{err}");
    assert_eq!(read(&app.join("cxpm.toml")), before);
}

#[test]
fn lockfile_keeps_registry_versions_until_update() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", MATH_MAIN);
    assert_ok(&w.cxpm(&app, &["add", "mathlib@1.0.0"]));

    // A newer compatible version is published.
    let mut index = read(&w.index.join("mathlib.toml"));
    index.push_str(&format!(
        "\n[[version]]\nversion = \"1.1.0\"\nurl = \"{}\"\nsha256 = \"{}\"\ncmake-args = [\"-DMATHLIB_OFFSET=100\"]\n",
        w.mathlib_url, w.mathlib_sha
    ));
    w.publish("mathlib", &index);

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "5\n", "locked 1.0.0 is kept");

    assert_ok(&w.cxpm(&app, &["update"]));
    assert!(read(&app.join("cxpm.lock")).contains("registry+mathlib@1.1.0"));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "105\n");
}

#[test]
fn git_packages_can_depend_on_registry_packages() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"textlib/text.hpp\"\n\
         int main() { std::cout << textlib::shout(\"reg\") << '\\n'; }\n",
    );
    let repo = &slash(&w.textlib_reg_git);
    assert_ok(&w.cxpm(&app, &["add", "textlib", "--git", repo]));
    let lock = read(&app.join("cxpm.lock"));
    assert!(lock.contains("registry+greet@1.0.0"), "{lock}");
    assert!(
        lock.contains(&format!("pin = \"{}\"", w.greet_rev)),
        "{lock}"
    );

    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "HELLO, REG!\n");
}

#[test]
fn unknown_packages_and_versions_are_reported() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", MATH_MAIN);
    let before = read(&app.join("cxpm.toml"));
    assert_fails_with(&w.cxpm(&app, &["add", "mathlb"]), "similar: mathlib");
    assert_fails_with(&w.cxpm(&app, &["add", "mathlb"]), "cxpm add mathlb --git");
    assert_fails_with(
        &w.cxpm(&app, &["add", "mathlib@3"]),
        "available: 1.0.0, 2.0.0",
    );
    assert_eq!(read(&app.join("cxpm.toml")), before);
}

#[test]
fn remove_drops_the_dependency_and_its_lock_entries() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let app = w.new_project("app", "int main() {}\n");
    assert_ok(&w.cxpm(&app, &["add", "calclib", "greet"]));
    assert_ok(&w.cxpm(&app, &["remove", "calclib"]));
    let manifest = read(&app.join("cxpm.toml"));
    assert!(!manifest.contains("calclib"), "{manifest}");
    let lock = read(&app.join("cxpm.lock"));
    assert!(
        !lock.contains("calclib") && !lock.contains("mathlib"),
        "{lock}"
    );
    assert!(lock.contains("greet"), "{lock}");
    assert_fails_with(&w.cxpm(&app, &["remove", "calclib"]), "not a dependency");
}

#[test]
fn search_lists_matching_packages() {
    let w = World::new();
    w.standard_index();
    let o = w.cxpm(&w.root, &["search"]);
    assert_ok(&o);
    let out = stdout(&o);
    assert!(
        out.contains("calclib") && out.contains("greet") && out.contains("mathlib"),
        "{out}"
    );
    let o = w.cxpm(&w.root, &["search", "sums"]);
    assert_ok(&o);
    assert!(
        stdout(&o).starts_with("calclib  1.0.0  Describes sums"),
        "{}",
        stdout(&o)
    );
    assert_fails_with(&w.cxpm(&w.root, &["search", "zzz"]), "no packages match");
}

#[test]
fn builtin_registry_is_used_without_cxpm_registry() {
    let tmp = tempfile::tempdir().unwrap();
    let o = cxpm(tmp.path(), &["search", "fmt"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("fmt"), "{}", stdout(&o));
}

#[test]
fn single_file_with_a_registry_package() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let dir = w.root.join("scratch");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("sum.cpp"),
        format!("// cxpm: mathlib@1\n{MATH_MAIN}"),
    )
    .unwrap();
    let o = w.cxpm(&dir, &["run", "sum.cpp"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "5\n");
    // Only the editor database is written next to the file, and it knows
    // where the library's headers are.
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["compile_commands.json", "sum.cpp"]);
    let db = fs::read_to_string(dir.join("compile_commands.json")).unwrap();
    assert!(db.contains("mathlib"), "{db}");

    fs::write(dir.join("bad.cpp"), "// cxpm: nosuchlib\nint main() {}\n").unwrap();
    assert_fails_with(&w.cxpm(&dir, &["run", "bad.cpp"]), "nosuchlib");
}

#[test]
fn recipes_can_point_into_a_subfolder_of_the_download() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    // greet's headers live in include/greet/; the recipe points at include/.
    let recipe = |name: &str, subdir: &str| {
        format!(
            "name = \"{name}\"\ndescription = \"Greet from a subfolder\"\n\n\
             [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\nsubdir = \"{subdir}\"\n",
            slash(&w.greet_git),
            w.greet_rev
        )
    };
    w.publish("nested", &recipe("nested", "include"));
    w.publish("missing", &recipe("missing", "no/such/dir"));
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"greet/greet.hpp\"\n\
         int main() { std::cout << greet::hello(\"sub\") << '\\n'; }\n",
    );
    assert_ok(&w.cxpm(&app, &["add", "nested"]));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "Hello, sub!\n");

    assert_fails_with(
        &w.cxpm(&app, &["add", "missing"]),
        "no/such/dir is not in the download",
    );
}

#[test]
fn recipes_can_say_what_to_compile() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    // A C library with no build system (like sqlite's amalgamation), plus a
    // CMakeLists.txt that would fail: the recipe's sources win.
    let up = w.root.join("upstream/cstats");
    fs::create_dir_all(up.join("inc")).unwrap();
    fs::write(
        up.join("cstats.c"),
        "#include <stdlib.h>\n#include \"cstats.h\"\n\
         int cstats_sum(int a, int b) { int *p = malloc(sizeof *p); *p = a + b; int r = *p; free(p); return r; }\n",
    )
    .unwrap();
    fs::write(
        up.join("inc/cstats.h"),
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint cstats_sum(int a, int b);\n\
         #ifdef __cplusplus\n}\n#endif\n",
    )
    .unwrap();
    fs::write(
        up.join("CMakeLists.txt"),
        "message(FATAL_ERROR \"not used\")\n",
    )
    .unwrap();
    git_init_commit(&up);
    let rev = git(&up, &["rev-parse", "HEAD"]);
    w.publish(
        "cstats",
        &format!(
            "name = \"cstats\"\ndescription = \"Sums, in C\"\n\n\
             [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{rev}\"\n\
             sources = [\"*.c\"]\ninclude = [\"inc\"]\n",
            slash(&up)
        ),
    );
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"cstats.h\"\n\
         int main() { std::cout << cstats_sum(40, 2) << '\\n'; }\n",
    );
    assert_ok(&w.cxpm(&app, &["add", "cstats"]));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "42\n");
    assert!(!stderr(&o).contains("(cmake)"), "{}", stderr(&o));
}

#[test]
fn missing_system_libraries_are_named_with_the_install_command() {
    if !have(TOOLS) || !cfg!(target_os = "linux") {
        return;
    }
    let w = World::new();
    w.publish(
        "needy",
        &format!(
            "name = \"needy\"\ndescription = \"Needs a system library\"\n\n\
             [system.linux]\npkg-config = [\"cxpm-test-no-such-lib\"]\n\
             apt = \"libnosuch-dev\"\ndnf = \"nosuch-devel\"\npacman = \"nosuch\"\n\n\
             [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\n",
            slash(&w.greet_git),
            w.greet_rev
        ),
    );
    let app = w.new_project(
        "app",
        "#include <iostream>\n#include \"greet/greet.hpp\"\n\
         int main() { std::cout << greet::hello(\"x\") << '\\n'; }\n",
    );
    assert_ok(&w.cxpm(&app, &["add", "needy"]));
    let o = w.cxpm(&app, &["run"]);
    // Only a warning: this package builds anyway.
    assert_ok(&o);
    let err = stderr(&o);
    assert!(
        err.contains(
            "`needy` needs system libraries that seem to be missing: cxpm-test-no-such-lib"
        ),
        "{err}"
    );
    assert!(err.contains("Install"), "{err}");
}

#[test]
fn unsupported_on_this_os_is_said_plainly() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.publish(
        "nowhere",
        &format!(
            "name = \"nowhere\"\ndescription = \"Not on this OS\"\n\n\
             [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\n\n\
             [version.{}]\nunsupported = \"reasons\"\n",
            slash(&w.greet_git),
            w.greet_rev,
            std::env::consts::OS
        ),
    );
    let app = w.new_project("app", "int main() {}\n");
    // "windows", "linux", ...; with MinGW: "Windows with MinGW".
    let on = if mingw() {
        "Windows with MinGW".to_string()
    } else if cfg!(windows) {
        "Windows with clang".to_string()
    } else {
        std::env::consts::OS.to_string()
    };
    assert_fails_with(
        &w.cxpm(&app, &["add", "nowhere"]),
        &format!("`nowhere` doesn't build on {on} yet: reasons"),
    );
}

#[test]
fn cmake_targets_are_found_when_a_recipe_names_none() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    // Like an imported vcpkg port without a usage file: the package name only.
    w.publish(
        "mathlib",
        &format!(
            "name = \"mathlib\"\ndescription = \"Adds numbers\"\ncmake-package = \"mathlib\"\n\n\
             [[version]]\nversion = \"1.0.0\"\nurl = \"{}\"\nsha256 = \"{}\"\n",
            w.mathlib_url, w.mathlib_sha
        ),
    );
    let app = w.new_project("app", MATH_MAIN);
    assert_ok(&w.cxpm(&app, &["add", "mathlib"]));
    let o = w.cxpm(&app, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "5\n");
    // Export links the targets cxpm found.
    assert_ok(&w.cxpm(&app, &["export", "cmake"]));
    let lists = fs::read_to_string(app.join("CMakeLists.txt")).unwrap();
    assert!(lists.contains("find_package(mathlib REQUIRED)"), "{lists}");
    assert!(lists.contains("mathlib::mathlib"), "{lists}");
}

#[test]
fn search_json_is_machine_readable() {
    let w = World::new();
    w.standard_index();
    let o = w.cxpm(&w.root, &["search", "sums", "--json"]);
    assert_ok(&o);
    let list: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(list[0]["name"], "calclib");
    assert_eq!(list[0]["version"], "1.0.0");
    assert_eq!(list[0]["description"], "Describes sums");
    // No match: an empty list, not an error.
    let o = w.cxpm(&w.root, &["search", "zzz", "--json"]);
    assert_ok(&o);
    assert_eq!(stdout(&o).trim(), "[]");
}

#[test]
fn recipes_can_name_system_libraries_to_link() {
    if !have(TOOLS) || !cfg!(target_os = "linux") {
        return;
    }
    let w = World::new();
    w.publish(
        "netlib",
        &format!(
            "name = \"netlib\"\ndescription = \"Header-only, needs a system library\"\n\n\
             [[version]]\nversion = \"1.0.0\"\ngit = \"{}\"\nrev = \"{}\"\n\n\
             [version.linux]\nlink = [\"cxpm_no_such_system_lib\"]\n",
            slash(&w.greet_git),
            w.greet_rev
        ),
    );
    let app = w.new_project("app", "int main() {}\n");
    assert_ok(&w.cxpm(&app, &["add", "netlib"]));
    // The linker is asked for it (and, since it doesn't exist, says so).
    let o = w.cxpm(&app, &["build"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("cxpm_no_such_system_lib"),
        "{}",
        stderr(&o)
    );
}

/// A fresh clone with no cxpm.toml: `cxpm run` builds the code it finds and
/// adds the libraries its includes name (headers.txt), writing nothing but
/// build/. `cxpm init` then saves the same settings.
#[test]
fn clone_without_cxpm_toml_runs() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    fs::write(w.index.join("headers.txt"), "mathlib/ mathlib\n").unwrap();
    let dir = w.root.join("Cloned Repo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cpp"), MATH_MAIN).unwrap();

    let o = w.cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "1005\n", "newest mathlib, 2.0.0");
    assert!(
        stderr(&o).contains("No cxpm.toml here: building *.cpp with mathlib 2.0.0"),
        "{}",
        stderr(&o)
    );
    assert!(!dir.join("cxpm.toml").exists());
    assert!(
        !dir.join("cxpm.lock").exists(),
        "the lockfile stays in build/"
    );
    assert!(dir.join("build/cxpm.lock").is_file());
    assert!(
        !dir.join(".ninja_log").exists(),
        "ninja's logs stay in build/"
    );

    let o = w.cxpm(&dir, &["init"]);
    assert_ok(&o);
    assert!(
        stderr(&o).contains("libraries  mathlib 2.0.0"),
        "{}",
        stderr(&o)
    );
    let toml = read(&dir.join("cxpm.toml"));
    assert!(toml.contains("mathlib = \"2.0.0\""), "{toml}");
    assert!(toml.contains("name = \"Cloned-Repo\""), "{toml}");
    let o = w.cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "1005\n");
}

/// A CMake project cloned without cxpm.toml: `cxpm run` builds it with its
/// CMakeLists.txt and fetches the libraries its find_package calls name.
#[test]
fn cmake_clone_without_cxpm_toml_runs() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    w.standard_index();
    let dir = w.root.join("cmake-clone");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.cpp"), MATH_MAIN).unwrap();
    fs::write(
        dir.join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.16)\nproject(clone CXX)\n\
         find_package(mathlib REQUIRED)\nfind_package(Threads)\nfind_package(Boost QUIET)\n\
         add_executable(clone src/main.cpp)\n\
         target_link_libraries(clone PRIVATE mathlib::mathlib)\n",
    )
    .unwrap();

    let o = w.cxpm(&dir, &["run"]);
    assert_ok(&o);
    assert_eq!(stdout(&o), "1005\n");
    assert!(
        stderr(&o).contains("No cxpm.toml here: building with CMakeLists.txt and mathlib 2.0.0"),
        "{}",
        stderr(&o)
    );
    assert!(!dir.join("cxpm.toml").exists());
    assert!(!dir.join("cxpm.lock").exists());

    let o = cxpm_with_input_env(
        &dir,
        &["init"],
        "y\n",
        &[("CXPM_HOME", &w.home), ("CXPM_REGISTRY", &w.index)],
    );
    assert_ok(&o);
    let toml = read(&dir.join("cxpm.toml"));
    assert!(toml.contains("backend = \"cmake\""), "{toml}");
    assert!(toml.contains("mathlib = \"2.0.0\""), "{toml}");
}
