//! Parse and write `cxpm.toml`.
//!
//! Pure data in, data out: this crate never touches the filesystem.

mod dependency;

pub use dependency::{Dependency, DependencySource, GitRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE_NAME: &str = "cxpm.toml";
pub const DEFAULT_STD: &str = "c++20";
const SUPPORTED_STDS: &[&str] = &["c++11", "c++14", "c++17", "c++20", "c++23", "c++26"];

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("invalid {FILE_NAME}: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid {FILE_NAME}: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub package: Package,
    #[serde(default, skip_serializing_if = "BuildSection::is_default")]
    pub build: BuildSection,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, Dependency>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub targets: BTreeMap<String, Target>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    pub version: String,
    #[serde(default = "default_std")]
    pub std: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildSection {
    #[serde(default)]
    pub backend: Backend,
}

impl BuildSection {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Cmake,
    Native,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(rename = "type")]
    pub kind: TargetKind,
    #[serde(default = "default_sources")]
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Bin,
    Lib,
}

fn default_std() -> String {
    DEFAULT_STD.to_string()
}

fn default_sources() -> Vec<String> {
    vec!["src/**/*.cpp".to_string()]
}

impl Manifest {
    /// The manifest `cxpm init` writes.
    pub fn new_bin(name: &str) -> Result<Self, ManifestError> {
        let m = Manifest {
            package: Package {
                name: name.to_string(),
                version: "0.1.0".to_string(),
                std: default_std(),
            },
            // Phase 0 only ships the native backend, so new projects opt into it.
            build: BuildSection {
                backend: Backend::Native,
            },
            dependencies: BTreeMap::new(),
            targets: BTreeMap::new(),
        };
        m.validate()?;
        Ok(m)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("manifest is always serializable")
    }

    /// Targets to build. With no `[targets]` table, the package is a single
    /// binary named after the package, built from `src/**/*.cpp`.
    pub fn effective_targets(&self) -> BTreeMap<String, Target> {
        if !self.targets.is_empty() {
            return self.targets.clone();
        }
        BTreeMap::from([(
            self.package.name.clone(),
            Target {
                kind: TargetKind::Bin,
                sources: default_sources(),
                include: Vec::new(),
            },
        )])
    }

    fn validate(&self) -> Result<(), ManifestError> {
        let invalid = |msg: String| Err(ManifestError::Invalid(msg));
        if !is_valid_name(&self.package.name) {
            return invalid(format!(
                "package name `{}` must be non-empty and use only letters, digits, `-` and `_`",
                self.package.name
            ));
        }
        if self.package.version.trim().is_empty() {
            return invalid("package version must not be empty".into());
        }
        if !SUPPORTED_STDS.contains(&self.package.std.as_str()) {
            return invalid(format!(
                "unsupported std `{}` (expected one of: {})",
                self.package.std,
                SUPPORTED_STDS.join(", ")
            ));
        }
        for name in self.dependencies.keys() {
            if !is_valid_name(name) {
                return invalid(format!(
                    "dependency name `{name}` must use only letters, digits, `-` and `_`"
                ));
            }
        }
        for (name, target) in &self.targets {
            if !is_valid_name(name) {
                return invalid(format!(
                    "target name `{name}` must use only letters, digits, `-` and `_`"
                ));
            }
            if target.sources.is_empty() {
                return invalid(format!("target `{name}` has no source patterns"));
            }
        }
        Ok(())
    }
}

impl std::str::FromStr for Manifest {
    type Err = ManifestError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let m: Manifest = toml::from_str(s)?;
        m.validate()?;
        Ok(m)
    }
}

pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Manifest, ManifestError> {
        s.parse()
    }

    #[test]
    fn minimal_manifest_uses_defaults() {
        let m = parse("[package]\nname = \"hello\"\nversion = \"0.1.0\"\n").unwrap();
        assert_eq!(m.package.std, DEFAULT_STD);
        assert_eq!(m.build.backend, Backend::Cmake);
        assert!(m.targets.is_empty());
    }

    #[test]
    fn no_targets_means_one_default_binary() {
        let m = parse("[package]\nname = \"hello\"\nversion = \"0.1.0\"\n").unwrap();
        let targets = m.effective_targets();
        assert_eq!(targets.len(), 1);
        let t = &targets["hello"];
        assert_eq!(t.kind, TargetKind::Bin);
        assert_eq!(t.sources, vec!["src/**/*.cpp"]);
    }

    #[test]
    fn explicit_targets_replace_the_default() {
        let m = parse(
            r#"
            [package]
            name = "app"
            version = "1.0.0"

            [targets.mathlib]
            type = "lib"
            sources = ["lib/**/*.cpp"]
            include = ["lib/include"]

            [targets.app]
            type = "bin"
            "#,
        )
        .unwrap();
        let targets = m.effective_targets();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets["mathlib"].kind, TargetKind::Lib);
        assert_eq!(targets["mathlib"].include, vec!["lib/include"]);
        assert_eq!(targets["app"].sources, vec!["src/**/*.cpp"]);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let err = parse("[package]\nname = \"a\"\nversion = \"1\"\nnmae = \"typo\"\n").unwrap_err();
        assert!(err.to_string().contains("nmae"), "{err}");
    }

    #[test]
    fn unknown_backend_is_rejected() {
        let err = parse("[package]\nname = \"a\"\nversion = \"1\"\n[build]\nbackend = \"scons\"\n")
            .unwrap_err();
        assert!(err.to_string().contains("scons"), "{err}");
    }

    #[test]
    fn bad_std_is_rejected() {
        let err = parse("[package]\nname = \"a\"\nversion = \"1\"\nstd = \"c++99\"\n").unwrap_err();
        assert!(err.to_string().contains("unsupported std"), "{err}");
    }

    #[test]
    fn bad_names_are_rejected() {
        for name in ["", "has space", "dot.name", "slash/name"] {
            let src = format!("[package]\nname = \"{name}\"\nversion = \"1\"\n");
            assert!(parse(&src).is_err(), "accepted `{name}`");
        }
    }

    #[test]
    fn empty_sources_are_rejected() {
        let err = parse(
            "[package]\nname = \"a\"\nversion = \"1\"\n[targets.a]\ntype = \"bin\"\nsources = []\n",
        )
        .unwrap_err();
        assert!(err.to_string().contains("no source patterns"), "{err}");
    }

    fn deps(table: &str) -> Result<Manifest, ManifestError> {
        parse(&format!(
            "[package]\nname = \"a\"\nversion = \"1\"\n[dependencies]\n{table}\n"
        ))
    }

    #[test]
    fn git_dependencies() {
        let m = deps(
            r#"
            a = { git = "https://x/a" }
            b = { git = "https://x/b", tag = "v1" }
            c = { git = "https://x/c", branch = "dev" }
            d = { git = "https://x/d", rev = "abc123" }
            "#,
        )
        .unwrap();
        let refs: Vec<_> = m
            .dependencies
            .values()
            .map(|d| match &d.source {
                DependencySource::Git { reference, .. } => reference.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            refs,
            [
                GitRef::DefaultBranch,
                GitRef::Tag("v1".into()),
                GitRef::Branch("dev".into()),
                GitRef::Rev("abc123".into()),
            ]
        );
    }

    #[test]
    fn url_and_path_dependencies() {
        let sha = "AB".repeat(32);
        let m = deps(&format!(
            "t = {{ url = \"https://x/t.tar.gz\", sha256 = \"{sha}\" }}\np = {{ path = \"../p\" }}"
        ))
        .unwrap();
        assert_eq!(
            m.dependencies["t"].source,
            DependencySource::Url {
                url: "https://x/t.tar.gz".into(),
                sha256: Some("ab".repeat(32)), // normalized to lowercase
            }
        );
        assert_eq!(
            m.dependencies["p"].source,
            DependencySource::Path {
                path: "../p".into()
            }
        );
    }

    #[test]
    fn invalid_dependencies_explain_themselves() {
        let cases = [
            ("a = \"^11\"", "needs the package registry"),
            ("a = {}", "exactly one of"),
            ("a = { git = \"x\", url = \"y\" }", "exactly one of"),
            (
                "a = { git = \"x\", tag = \"1\", rev = \"2\" }",
                "only one of",
            ),
            (
                "a = { git = \"x\", sha256 = \"00\" }",
                "only used with `url`",
            ),
            ("a = { url = \"x\", tag = \"1\" }", "only used with `git`"),
            ("a = { url = \"x\", sha256 = \"xyz\" }", "64 hex"),
            ("a = { path = \"x\", tag = \"1\" }", "no other keys"),
            ("a = { gti = \"x\" }", "gti"),
            ("\"bad name\" = { path = \"x\" }", "dependency name"),
        ];
        for (table, expected) in cases {
            let err = deps(table).expect_err(table).to_string();
            assert!(err.contains(expected), "{table}: {err}");
        }
    }

    #[test]
    fn cmake_args_work_with_any_source() {
        let m = deps(
            "a = { git = \"https://x/a\", cmake-args = [\"-DA_TESTS=OFF\"] }\nb = { path = \"b\" }",
        )
        .unwrap();
        assert_eq!(m.dependencies["a"].cmake_args, ["-DA_TESTS=OFF"]);
        assert!(m.dependencies["b"].cmake_args.is_empty());
        assert_eq!(parse(&m.to_toml()).unwrap(), m);
    }

    #[test]
    fn dependencies_round_trip() {
        let m = deps(
            "a = { git = \"https://x/a\", tag = \"v1\" }\nb = { url = \"https://x/b\" }\nc = { path = \"c\" }",
        )
        .unwrap();
        assert_eq!(parse(&m.to_toml()).unwrap(), m);
    }

    #[test]
    fn init_manifest_snapshot() {
        insta::assert_snapshot!(Manifest::new_bin("hello").unwrap().to_toml());
    }

    #[test]
    fn write_then_parse_round_trips() {
        let original = Manifest::new_bin("hello").unwrap();
        let reparsed = parse(&original.to_toml()).unwrap();
        assert_eq!(original, reparsed);
    }
}
