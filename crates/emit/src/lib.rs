//! Write integration files so other tools understand a cxpm project.
//!
//! Phase 0: `compile_commands.json` (clangd and IDEs).
//! Later: CMake package config and pkg-config `.pc` files.

use serde::{Deserialize, Serialize};

/// One entry of a JSON compilation database.
/// <https://clang.llvm.org/docs/JSONCompilationDatabase.html>
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileCommand {
    /// Absolute working directory of the compile.
    pub directory: String,
    pub file: String,
    pub arguments: Vec<String>,
    pub output: String,
}

pub fn compile_commands_json(commands: &[CompileCommand]) -> String {
    let mut s = serde_json::to_string_pretty(commands).expect("always serializable");
    s.push('\n');
    s
}

/// Read a database written by [`compile_commands_json`]. Databases from other
/// tools may use fields cxpm doesn't write (`command`) and fail to parse.
pub fn parse_compile_commands(text: &str) -> Result<Vec<CompileCommand>, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compile_commands_snapshot() {
        let cmds = vec![CompileCommand {
            directory: "/home/me/hello".into(),
            file: "src/main.cpp".into(),
            arguments: vec![
                "c++".into(),
                "-std=c++20".into(),
                "-c".into(),
                "src/main.cpp".into(),
                "-o".into(),
                "build/debug/obj/hello/src/main.cpp.o".into(),
            ],
            output: "build/debug/obj/hello/src/main.cpp.o".into(),
        }];
        insta::assert_snapshot!(compile_commands_json(&cmds));
    }

    #[test]
    fn reads_back_what_it_writes() {
        let cmds = vec![CompileCommand {
            directory: "/d".into(),
            file: "/d/a.cpp".into(),
            arguments: vec!["c++".into()],
            output: "a.o".into(),
        }];
        assert_eq!(
            parse_compile_commands(&compile_commands_json(&cmds)).unwrap(),
            cmds
        );
        assert!(
            parse_compile_commands(r#"[{"directory":"/d","file":"a.cpp","command":"c++ a.cpp"}]"#)
                .is_err()
        );
    }

    #[test]
    fn empty_database_is_valid_json() {
        let parsed: serde_json::Value = serde_json::from_str(&compile_commands_json(&[])).unwrap();
        assert_eq!(parsed, serde_json::json!([]));
    }
}
