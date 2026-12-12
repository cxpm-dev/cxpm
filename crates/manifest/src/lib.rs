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
    /// Only for this package's own tests; not passed on to packages that depend on it.
    #[serde(
        default,
        rename = "dev-dependencies",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub dev_dependencies: BTreeMap<String, Dependency>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub targets: BTreeMap<String, Target>,
}

/// Which dependency table to edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Normal,
    Dev,
}

impl Section {
    fn table(self) -> &'static str {
        match self {
            Section::Normal => "dependencies",
            Section::Dev => "dev-dependencies",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    pub version: String,
    #[serde(default = "default_std")]
    pub std: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildSection {
    #[serde(default)]
    pub backend: Backend,
    /// Debug builds use AddressSanitizer and UndefinedBehaviorSanitizer
    /// (native backend, where supported). On unless set to false.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub sanitize: bool,
}

impl Default for BuildSection {
    fn default() -> Self {
        BuildSection {
            backend: Backend::default(),
            sanitize: true,
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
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
    /// Prebuilt library files in the project (`libs/libglfw3.a`) and system
    /// libraries (`opengl32`) that the project's programs and tests link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub link: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Bin,
    Lib,
    /// Built and run by `cxpm test`.
    Test,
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
                sanitize: true,
            },
            dependencies: BTreeMap::new(),
            dev_dependencies: BTreeMap::new(),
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
                link: Vec::new(),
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
        for name in self.dependencies.keys().chain(self.dev_dependencies.keys()) {
            if !is_valid_name(name) {
                return invalid(format!(
                    "dependency name `{name}` must use only letters, digits, `-` and `_`"
                ));
            }
        }
        if let Some(name) = self
            .dev_dependencies
            .keys()
            .find(|n| self.dependencies.contains_key(*n))
        {
            return invalid(format!(
                "`{name}` is in both [dependencies] and [dev-dependencies]"
            ));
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

/// Add or replace one dependency in `cxpm.toml` text, keeping comments and
/// formatting. Moves it out of the other dependency table if it was there.
/// The result is validated.
pub fn add_dependency(
    text: &str,
    section: Section,
    name: &str,
    dep: &Dependency,
) -> Result<String, ManifestError> {
    if !is_valid_name(name) {
        return Err(ManifestError::Invalid(format!(
            "dependency name `{name}` must use only letters, digits, `-` and `_`"
        )));
    }
    let mut doc = edit_doc(text)?;
    let other = match section {
        Section::Normal => Section::Dev,
        Section::Dev => Section::Normal,
    };
    if let Some(t) = doc
        .get_mut(other.table())
        .and_then(|d| d.as_table_like_mut())
    {
        t.remove(name);
    }
    let table = doc
        .entry(section.table())
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()
        .ok_or_else(|| ManifestError::Invalid(format!("[{}] must be a table", section.table())))?;
    table.insert(name, toml_edit::value(dep.to_toml_value()));
    let out = doc.to_string();
    out.parse::<Manifest>()?;
    Ok(out)
}

/// Remove one dependency (from either table). Returns None if it wasn't there.
pub fn remove_dependency(text: &str, name: &str) -> Result<Option<String>, ManifestError> {
    let mut doc = edit_doc(text)?;
    let mut removed = false;
    for section in [Section::Normal, Section::Dev] {
        removed |= doc
            .get_mut(section.table())
            .and_then(|d| d.as_table_like_mut())
            .and_then(|t| t.remove(name))
            .is_some();
    }
    Ok(removed.then(|| doc.to_string()))
}

fn edit_doc(text: &str) -> Result<toml_edit::DocumentMut, ManifestError> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| ManifestError::Invalid(e.to_string()))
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
            ("a = \"not a version\"", "invalid version requirement"),
            ("a = { version = \"^1\", git = \"x\" }", "can't be combined"),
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
    fn registry_dependencies() {
        let m =
            deps("fmt = \"11.0.2\"\nspdlog = { version = \"^1.14\", cmake-args = [\"-DX=1\"] }")
                .unwrap();
        assert_eq!(
            m.dependencies["fmt"].source,
            DependencySource::Registry {
                version: "11.0.2".into()
            }
        );
        assert_eq!(m.dependencies["spdlog"].cmake_args, ["-DX=1"]);
        assert_eq!(parse(&m.to_toml()).unwrap(), m);
    }

    const BASE: &str = "# my project\n[package]\nname = \"a\" # the name\nversion = \"1\"\n";

    #[test]
    fn add_dependency_keeps_comments_and_creates_the_table() {
        let fmt = Dependency {
            source: DependencySource::Registry {
                version: "11.0.2".into(),
            },
            cmake_args: vec![],
        };
        let out = add_dependency(BASE, Section::Normal, "fmt", &fmt).unwrap();
        assert!(out.starts_with(BASE), "{out}");
        assert!(out.contains("[dependencies]\nfmt = \"11.0.2\"\n"), "{out}");

        let git = Dependency {
            source: DependencySource::Git {
                git: "https://x/g".into(),
                reference: GitRef::Tag("v1".into()),
            },
            cmake_args: vec!["-DT=OFF".into()],
        };
        let out = add_dependency(&out, Section::Normal, "g", &git).unwrap();
        assert!(
            out.contains("g = { git = \"https://x/g\", tag = \"v1\", cmake-args = [\"-DT=OFF\"] }"),
            "{out}"
        );
        assert_eq!(parse(&out).unwrap().dependencies["g"], git);
    }

    #[test]
    fn add_dependency_replaces_an_existing_entry() {
        let text = format!("{BASE}[dependencies]\nfmt = \"10\"\n");
        let fmt = Dependency {
            source: DependencySource::Registry {
                version: "11".into(),
            },
            cmake_args: vec![],
        };
        let out = add_dependency(&text, Section::Normal, "fmt", &fmt).unwrap();
        assert!(out.ends_with("[dependencies]\nfmt = \"11\"\n"), "{out}");
    }

    #[test]
    fn remove_dependency_reports_whether_it_existed() {
        let text = format!("{BASE}[dependencies]\nfmt = \"11\"\njson = \"3\"\n");
        let out = remove_dependency(&text, "fmt").unwrap().unwrap();
        assert!(!out.contains("fmt"), "{out}");
        assert!(out.contains("json = \"3\""), "{out}");
        assert_eq!(remove_dependency(&out, "fmt").unwrap(), None);
    }

    #[test]
    fn dev_dependencies_and_test_targets() {
        let m = parse(
            "[package]\nname = \"a\"\nversion = \"1\"\n[dev-dependencies]\ncatch2 = \"3\"\n\
             [targets.unit]\ntype = \"test\"\nsources = [\"tests/*.cpp\"]\n",
        )
        .unwrap();
        assert!(m.dev_dependencies.contains_key("catch2"));
        assert_eq!(m.targets["unit"].kind, TargetKind::Test);
        assert_eq!(parse(&m.to_toml()).unwrap(), m);

        let err = parse(
            "[package]\nname = \"a\"\nversion = \"1\"\n[dependencies]\nx = \"1\"\n[dev-dependencies]\nx = \"1\"\n",
        )
        .unwrap_err();
        assert!(err.to_string().contains("in both"), "{err}");
    }

    #[test]
    fn add_dependency_moves_between_sections() {
        let catch2 = Dependency {
            source: DependencySource::Registry {
                version: "3".into(),
            },
            cmake_args: vec![],
        };
        let text = format!("{BASE}[dependencies]\ncatch2 = \"3\"\n");
        let out = add_dependency(&text, Section::Dev, "catch2", &catch2).unwrap();
        let m = parse(&out).unwrap();
        assert!(m.dependencies.is_empty());
        assert!(m.dev_dependencies.contains_key("catch2"));
        let out = remove_dependency(&out, "catch2").unwrap().unwrap();
        assert!(parse(&out).unwrap().dev_dependencies.is_empty());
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
