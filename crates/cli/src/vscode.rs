//! F5 in VS Code: `.vscode/launch.json` (one debug entry per program) and
//! `.vscode/tasks.json` (build with cxpm first), written after a debug build
//! in VS Code's terminal or in a folder that already has `.vscode/`. Files
//! cxpm wrote start with [`MARKER`]; without it they're the user's and left
//! alone.

use crate::existing::Toolchain;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub const MARKER: &str = "// Written by cxpm. Delete this line to keep your own changes.";

/// Whether to write the files: VS Code's terminal (and its forks) sets
/// `TERM_PROGRAM=vscode`; a `.vscode/` folder means the project is used there.
pub fn wanted(root: &Path, term_program: Option<&str>) -> bool {
    term_program == Some("vscode") || root.join(".vscode").is_dir()
}

/// Write launch.json and tasks.json for `programs` (name, absolute path),
/// the main program (`first`) first. Files without the marker are kept.
pub fn write(
    root: &Path,
    programs: &[(String, PathBuf)],
    first: &str,
    toolchain: Toolchain,
) -> Result<()> {
    if programs.is_empty() {
        return Ok(());
    }
    let mut list: Vec<(String, String)> = programs
        .iter()
        .map(|(name, path)| {
            let rel = path.strip_prefix(root).unwrap_or(path);
            (name.clone(), rel.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    list.sort_by_key(|(name, _)| name != first);
    let dir = root.join(".vscode");
    for (file, text) in [
        ("launch.json", launch_json(&list, toolchain)),
        ("tasks.json", tasks_json()),
    ] {
        let path = dir.join(file);
        let ours = match std::fs::read_to_string(&path) {
            Ok(old) => old.starts_with(MARKER),
            Err(_) => true,
        };
        if ours {
            crate::project::write_if_changed(&path, &text)?;
        }
    }
    Ok(())
}

/// One "Debug <program>" entry per program (name, path relative to the
/// project). The debugger goes with the compiler: gdb (MinGW, Linux), lldb
/// (macOS), Visual Studio's (clang with the Visual Studio libraries); all
/// through the Microsoft C/C++ extension.
pub fn launch_json(programs: &[(String, String)], toolchain: Toolchain) -> String {
    let configs: Vec<String> = programs
        .iter()
        .map(|(name, path)| {
            let mut fields = vec![
                format!("\"name\": {}", json_str(&format!("Debug {name}"))),
                format!(
                    "\"type\": \"{}\"",
                    if toolchain == Toolchain::Msvc {
                        "cppvsdbg"
                    } else {
                        "cppdbg"
                    }
                ),
                "\"request\": \"launch\"".to_string(),
                format!(
                    "\"program\": {}",
                    json_str(&format!("${{workspaceFolder}}/{path}"))
                ),
                "\"args\": []".to_string(),
                "\"cwd\": \"${workspaceFolder}\"".to_string(),
                "\"preLaunchTask\": \"cxpm build\"".to_string(),
            ];
            match toolchain {
                Toolchain::Msvc => fields.push("\"console\": \"integratedTerminal\"".into()),
                Toolchain::Macos => fields.push("\"MIMode\": \"lldb\"".into()),
                Toolchain::Linux | Toolchain::Mingw => {
                    fields.push("\"MIMode\": \"gdb\"".into());
                    fields.push(
                        "\"setupCommands\": [{ \"text\": \"-enable-pretty-printing\", \"ignoreFailures\": true }]"
                            .into(),
                    );
                }
            }
            if toolchain == Toolchain::Linux {
                // LeakSanitizer stops programs run under a debugger.
                fields.push(
                    "\"environment\": [{ \"name\": \"ASAN_OPTIONS\", \"value\": \"detect_leaks=0\" }]"
                        .into(),
                );
            }
            format!("    {{\n      {}\n    }}", fields.join(",\n      "))
        })
        .collect();
    format!(
        "{MARKER}\n{{\n  \"version\": \"0.2.0\",\n  \"configurations\": [\n{}\n  ]\n}}\n",
        configs.join(",\n")
    )
}

pub fn tasks_json() -> String {
    format!(
        r#"{MARKER}
{{
  "version": "2.0.0",
  "tasks": [
    {{
      "label": "cxpm build",
      "type": "shell",
      "command": "cxpm",
      "args": ["build"],
      "group": {{ "kind": "build", "isDefault": true }},
      "problemMatcher": ["$gcc"]
    }}
  ]
}}
"#
    )
}

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs() -> Vec<(String, String)> {
        vec![
            ("game".into(), "build/debug/game.exe".into()),
            ("editor".into(), "build/debug/editor.exe".into()),
        ]
    }

    #[test]
    fn launch_json_per_toolchain() {
        for (tc, name) in [
            (Toolchain::Mingw, "mingw"),
            (Toolchain::Msvc, "msvc"),
            (Toolchain::Linux, "linux"),
            (Toolchain::Macos, "macos"),
        ] {
            insta::assert_snapshot!(format!("launch_{name}"), launch_json(&programs(), tc));
        }
    }

    #[test]
    fn files_are_json_after_the_marker() {
        let parse = |text: &str| {
            let body = text.strip_prefix(MARKER).unwrap();
            serde_json::from_str::<serde_json::Value>(body).unwrap()
        };
        for tc in [
            Toolchain::Mingw,
            Toolchain::Msvc,
            Toolchain::Linux,
            Toolchain::Macos,
        ] {
            let v = parse(&launch_json(&programs(), tc));
            assert_eq!(v["configurations"].as_array().unwrap().len(), 2);
        }
        let v = parse(&tasks_json());
        // launch.json's preLaunchTask names this task.
        assert_eq!(v["tasks"][0]["label"], "cxpm build");
        let quoted = launch_json(&[("a\"b".into(), "x".into())], Toolchain::Linux);
        assert_eq!(parse(&quoted)["configurations"][0]["name"], "Debug a\"b");
    }

    #[test]
    fn tasks() {
        insta::assert_snapshot!(tasks_json());
    }

    #[test]
    fn writes_only_its_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let progs = vec![
            ("b".to_string(), root.join("build/debug/b")),
            ("a".to_string(), root.join("build/debug/a")),
        ];
        write(root, &progs, "a", Toolchain::Linux).unwrap();
        let launch = std::fs::read_to_string(root.join(".vscode/launch.json")).unwrap();
        assert!(launch.starts_with(MARKER));
        // The main program comes first: F5's default.
        assert!(launch.find("Debug a").unwrap() < launch.find("Debug b").unwrap());
        assert!(
            launch.contains("\"${workspaceFolder}/build/debug/a\""),
            "{launch}"
        );

        // The user's own tasks.json is kept.
        std::fs::write(root.join(".vscode/tasks.json"), "{ \"mine\": 1 }").unwrap();
        write(root, &progs[..1], "b", Toolchain::Linux).unwrap();
        let tasks = std::fs::read_to_string(root.join(".vscode/tasks.json")).unwrap();
        assert_eq!(tasks, "{ \"mine\": 1 }");
        let launch = std::fs::read_to_string(root.join(".vscode/launch.json")).unwrap();
        assert!(!launch.contains("Debug a"), "updated: {launch}");
    }

    #[test]
    fn wanted_in_vscode_or_with_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(wanted(tmp.path(), Some("vscode")));
        assert!(!wanted(tmp.path(), Some("iTerm.app")));
        assert!(!wanted(tmp.path(), None));
        std::fs::create_dir(tmp.path().join(".vscode")).unwrap();
        assert!(wanted(tmp.path(), None));
    }
}
