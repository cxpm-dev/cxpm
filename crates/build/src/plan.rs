use crate::config::BuildConfig;
use crate::native::{self, Flags};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Bin,
    Lib,
}

/// A target as the user described it (source globs, not yet expanded).
#[derive(Debug, Clone)]
pub struct TargetSpec {
    pub name: String,
    pub kind: TargetKind,
    pub sources: Vec<String>,
    pub include: Vec<String>,
}

/// A target with concrete files. All paths are relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedTarget {
    pub name: String,
    pub kind: TargetKind,
    pub sources: Vec<PathBuf>,
    pub include: Vec<PathBuf>,
    pub output: PathBuf,
}

/// Everything needed to write a ninja file. All paths are relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub cxx: String,
    pub build_dir: PathBuf,
    pub flags: Flags,
    pub targets: Vec<PlannedTarget>,
}

/// One compiler call, for `compile_commands.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub file: PathBuf,
    pub output: PathBuf,
    pub arguments: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("target `{target}`: invalid source pattern `{pattern}`: {msg}")]
    BadPattern {
        target: String,
        pattern: String,
        msg: String,
    },
    #[error("target `{target}`: no source files match {patterns}")]
    NoSources { target: String, patterns: String },
    #[error("project path is not valid UTF-8: {0}")]
    NonUtf8Root(PathBuf),
}

impl PlannedTarget {
    pub fn object_for(&self, build_dir: &Path, source: &Path) -> PathBuf {
        let mut file = source.as_os_str().to_owned();
        file.push(".o");
        build_dir.join("obj").join(&self.name).join(file)
    }
}

impl Plan {
    pub fn lib_outputs(&self) -> impl Iterator<Item = &Path> {
        self.targets
            .iter()
            .filter(|t| t.kind == TargetKind::Lib)
            .map(|t| t.output.as_path())
    }

    /// The compiler calls ninja will make, for `compile_commands.json`.
    /// Must stay in sync with the `cxx` rule in `ninja.rs`.
    pub fn compile_invocations(&self) -> Vec<Invocation> {
        let mut out = Vec::new();
        for t in &self.targets {
            for src in &t.sources {
                let obj = t.object_for(&self.build_dir, src);
                let mut args = vec![self.cxx.clone()];
                args.extend(self.flags.cflags.iter().cloned());
                args.extend(t.include.iter().map(|i| format!("-I{}", i.display())));
                args.extend([
                    "-c".into(),
                    src.display().to_string(),
                    "-o".into(),
                    obj.display().to_string(),
                ]);
                out.push(Invocation {
                    file: src.clone(),
                    output: obj,
                    arguments: args,
                });
            }
        }
        out
    }
}

/// Expand each target's source globs under `root` and build a [`Plan`].
///
/// Rule for Phase 0: every binary links every library in the package, and
/// library include dirs are visible to every target.
pub fn plan(
    root: &Path,
    specs: &[TargetSpec],
    cfg: &BuildConfig,
    cxx: &str,
) -> Result<Plan, PlanError> {
    let build_dir = PathBuf::from("build").join(cfg.profile.dir_name());
    let lib_includes: Vec<PathBuf> = specs
        .iter()
        .filter(|s| s.kind == TargetKind::Lib)
        .flat_map(|s| s.include.iter().map(PathBuf::from))
        .collect();

    let mut targets = Vec::with_capacity(specs.len());
    for spec in specs {
        let sources = expand_sources(root, spec)?;
        let mut include: Vec<PathBuf> = spec.include.iter().map(PathBuf::from).collect();
        for inc in &lib_includes {
            if !include.contains(inc) {
                include.push(inc.clone());
            }
        }
        let output = match spec.kind {
            TargetKind::Bin => build_dir.join(&spec.name),
            TargetKind::Lib => build_dir.join(format!("lib{}.a", spec.name)),
        };
        targets.push(PlannedTarget {
            name: spec.name.clone(),
            kind: spec.kind,
            sources,
            include,
            output,
        });
    }

    Ok(Plan {
        cxx: cxx.to_string(),
        build_dir,
        flags: native::translate(cfg),
        targets,
    })
}

fn expand_sources(root: &Path, spec: &TargetSpec) -> Result<Vec<PathBuf>, PlanError> {
    let root_str = root
        .to_str()
        .ok_or_else(|| PlanError::NonUtf8Root(root.to_path_buf()))?;
    let escaped_root = glob::Pattern::escape(root_str);
    let bad = |pattern: &str, msg: String| PlanError::BadPattern {
        target: spec.name.clone(),
        pattern: pattern.to_string(),
        msg,
    };

    let mut found = BTreeSet::new();
    for pattern in &spec.sources {
        let full = format!("{escaped_root}/{pattern}");
        let entries = glob::glob(&full).map_err(|e| bad(pattern, e.to_string()))?;
        for entry in entries {
            let path = entry.map_err(|e| bad(pattern, e.to_string()))?;
            if path.is_file() {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                found.insert(rel);
            }
        }
    }
    if found.is_empty() {
        return Err(PlanError::NoSources {
            target: spec.name.clone(),
            patterns: spec.sources.join(", "),
        });
    }
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Link, Profile};
    use std::fs;

    fn cfg(profile: Profile) -> BuildConfig {
        BuildConfig {
            profile,
            link: Link::Dynamic,
            lto: false,
            std: "c++20".into(),
            extra_args: vec![],
        }
    }

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "").unwrap();
    }

    fn bin(name: &str) -> TargetSpec {
        TargetSpec {
            name: name.into(),
            kind: TargetKind::Bin,
            sources: vec!["src/**/*.cpp".into()],
            include: vec![],
        }
    }

    #[test]
    fn globs_expand_sorted_and_relative() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        touch(dir.path(), "src/util/b.cpp");
        touch(dir.path(), "src/util/a.cpp");
        touch(dir.path(), "src/notes.txt");

        let p = plan(dir.path(), &[bin("app")], &cfg(Profile::Debug), "c++").unwrap();
        let t = &p.targets[0];
        assert_eq!(
            t.sources,
            vec![
                PathBuf::from("src/main.cpp"),
                PathBuf::from("src/util/a.cpp"),
                PathBuf::from("src/util/b.cpp"),
            ]
        );
        assert_eq!(t.output, PathBuf::from("build/debug/app"));
    }

    #[test]
    fn release_uses_release_dir() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        let p = plan(dir.path(), &[bin("app")], &cfg(Profile::Release), "c++").unwrap();
        assert_eq!(p.targets[0].output, PathBuf::from("build/release/app"));
    }

    #[test]
    fn project_path_with_glob_characters_works() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("weird [dir]");
        touch(&root, "src/main.cpp");
        let p = plan(&root, &[bin("app")], &cfg(Profile::Debug), "c++").unwrap();
        assert_eq!(p.targets[0].sources, vec![PathBuf::from("src/main.cpp")]);
    }

    #[test]
    fn no_matching_sources_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = plan(dir.path(), &[bin("app")], &cfg(Profile::Debug), "c++").unwrap_err();
        assert!(err.to_string().contains("no source files match"), "{err}");
    }

    #[test]
    fn lib_includes_are_visible_to_bins() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        touch(dir.path(), "lib/math.cpp");
        let lib = TargetSpec {
            name: "math".into(),
            kind: TargetKind::Lib,
            sources: vec!["lib/*.cpp".into()],
            include: vec!["lib/include".into()],
        };
        let p = plan(dir.path(), &[lib, bin("app")], &cfg(Profile::Debug), "c++").unwrap();
        assert_eq!(p.targets[0].output, PathBuf::from("build/debug/libmath.a"));
        assert_eq!(p.targets[1].include, vec![PathBuf::from("lib/include")]);
    }

    #[test]
    fn compile_invocations_match_targets() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "src/main.cpp");
        let p = plan(dir.path(), &[bin("app")], &cfg(Profile::Debug), "g++").unwrap();
        let inv = p.compile_invocations();
        assert_eq!(inv.len(), 1);
        assert_eq!(
            inv[0].output,
            PathBuf::from("build/debug/obj/app/src/main.cpp.o")
        );
        assert_eq!(
            inv[0].arguments,
            [
                "g++",
                "-std=c++20",
                "-O0",
                "-g",
                "-c",
                "src/main.cpp",
                "-o",
                "build/debug/obj/app/src/main.cpp.o"
            ]
        );
    }
}
