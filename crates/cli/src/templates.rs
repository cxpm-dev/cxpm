//! Starter projects for `cxpm init --template <name>` (like `bun create`).
//!
//! Each template is a few files with `{{name}}` (the package name) and
//! `{{ident}}` (the name as a C++ identifier) filled in, the registry packages
//! it uses, and extra `cxpm.toml` sections.

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Template {
    /// A program (the default)
    #[default]
    App,
    /// A command-line tool: argument parsing (CLI11) and formatted output (fmt)
    Cli,
    /// A reusable library with a header, a source file and tests (doctest)
    Lib,
}

pub struct Rendered {
    /// (path relative to the project, contents)
    pub files: Vec<(String, String)>,
    pub dependencies: &'static [&'static str],
    pub dev_dependencies: &'static [&'static str],
    /// Appended to `cxpm.toml`.
    pub manifest_extra: String,
    /// What to try next: (command, what it does).
    pub next: Vec<(String, &'static str)>,
}

pub fn render(template: Template, name: &str) -> Rendered {
    let ident = name.replace('-', "_");
    let fill = |s: &str| s.replace("{{name}}", name).replace("{{ident}}", &ident);
    let files = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter().map(|(p, c)| (fill(p), fill(c))).collect()
    };
    match template {
        Template::App => Rendered {
            files: files(&[("src/main.cpp", APP_MAIN)]),
            dependencies: &[],
            dev_dependencies: &[],
            manifest_extra: String::new(),
            next: vec![("cxpm run".into(), "build and run it")],
        },
        Template::Cli => Rendered {
            files: files(&[("src/main.cpp", CLI_MAIN)]),
            dependencies: &["cli11", "fmt"],
            dev_dependencies: &[],
            manifest_extra: String::new(),
            next: vec![
                ("cxpm run -- --help".into(), "build it and see its options"),
                ("cxpm run -- Ada -n 2".into(), "run it with arguments"),
            ],
        },
        Template::Lib => Rendered {
            files: files(&[
                ("include/{{name}}/{{name}}.hpp", LIB_HEADER),
                ("src/{{name}}.cpp", LIB_SOURCE),
                ("tests/{{ident}}.cpp", LIB_TEST),
            ]),
            dependencies: &[],
            dev_dependencies: &["doctest"],
            manifest_extra: fill(LIB_TARGETS),
            next: vec![
                ("cxpm test".into(), "build the library and run its tests"),
                (
                    format!("cxpm add {name} --path <this folder>"),
                    "use it from another project",
                ),
            ],
        },
    }
}

const APP_MAIN: &str = r#"#include <iostream>

int main() {
    std::cout << "Hello from cxpm!\n";
}
"#;

const CLI_MAIN: &str = r#"// {{name}}: a command-line tool. Try: cxpm run -- --help
#include <CLI/CLI.hpp>
#include <fmt/core.h>

#include <string>

int main(int argc, char** argv) {
    CLI::App app{"{{name}}: says hello"};

    std::string who = "world";
    app.add_option("who", who, "Who to greet");
    int times = 1;
    app.add_option("-n,--times", times, "How many times")->check(CLI::PositiveNumber);
    bool shout = false;
    app.add_flag("-s,--shout", shout, "Greet loudly");

    CLI11_PARSE(app, argc, argv);

    for (int i = 0; i < times; ++i) {
        fmt::print("Hello, {}{}\n", who, shout ? "!!!" : ".");
    }
}
"#;

const LIB_TARGETS: &str = r#"
# The library: its headers are in include/, its code in src/. Programs and
# tests in this project (tests/*.cpp) link it automatically.
[targets.{{name}}]
type = "lib"
sources = ["src/**/*.cpp"]
include = ["include"]
"#;

const LIB_HEADER: &str = r#"#pragma once

#include <string>

namespace {{ident}} {

/// A greeting for `who`.
std::string greet(const std::string& who);

}  // namespace {{ident}}
"#;

const LIB_SOURCE: &str = r#"#include "{{name}}/{{name}}.hpp"

namespace {{ident}} {

std::string greet(const std::string& who) {
    return "Hello, " + who + "!";
}

}  // namespace {{ident}}
"#;

const LIB_TEST: &str = r#"#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include <doctest/doctest.h>

#include "{{name}}/{{name}}.hpp"

TEST_CASE("greet") {
    CHECK({{ident}}::greet("world") == "Hello, world!");
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_filled_in() {
        let r = render(Template::Lib, "my-lib");
        let paths: Vec<&str> = r.files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            [
                "include/my-lib/my-lib.hpp",
                "src/my-lib.cpp",
                "tests/my_lib.cpp"
            ]
        );
        for (_, contents) in &r.files {
            assert!(!contents.contains("{{"), "{contents}");
        }
        assert!(r.files[0].1.contains("namespace my_lib {"));
        assert!(r.manifest_extra.contains("[targets.my-lib]"));
    }

    #[test]
    fn every_template_renders() {
        for t in Template::value_variants() {
            let r = render(*t, "x");
            assert!(!r.files.is_empty());
            assert!(!r.next.is_empty());
        }
    }
}
