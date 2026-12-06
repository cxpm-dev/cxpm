//! The `[dependencies]` table.
//!
//! ```toml
//! [dependencies]
//! greet   = { git = "https://github.com/me/greet", tag = "v1.0" }
//! mathlib = { url = "https://example.com/mathlib-1.0.tar.gz", sha256 = "..." }
//! local   = { path = "../local" }
//! json    = { url = "...", sha256 = "...", cmake-args = ["-DJSON_BuildTests=OFF"] }
//! ```

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub source: DependencySource,
    /// Extra CMake arguments, used when the dependency is a CMake package
    /// (e.g. to turn off tests or examples the package doesn't ship).
    pub cmake_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencySource {
    Git { git: String, reference: GitRef },
    Url { url: String, sha256: Option<String> },
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitRef {
    DefaultBranch,
    Tag(String),
    Branch(String),
    Rev(String),
}

/// The table exactly as written in TOML, before checking which keys go together.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(skip_serializing_if = "Option::is_none")]
    git: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, rename = "cmake-args", skip_serializing_if = "Vec::is_empty")]
    cmake_args: Vec<String>,
}

impl TryFrom<Raw> for Dependency {
    type Error = String;

    fn try_from(raw: Raw) -> Result<Self, String> {
        let cmake_args = raw.cmake_args;
        let refs = [&raw.tag, &raw.branch, &raw.rev]
            .iter()
            .filter(|r| r.is_some())
            .count();
        let source = match (raw.git, raw.url, raw.path) {
            (Some(git), None, None) => {
                if raw.sha256.is_some() {
                    return Err("`sha256` is only used with `url` dependencies".into());
                }
                if refs > 1 {
                    return Err("use only one of `tag`, `branch` or `rev`".into());
                }
                let reference = match (raw.tag, raw.branch, raw.rev) {
                    (Some(t), _, _) => GitRef::Tag(t),
                    (_, Some(b), _) => GitRef::Branch(b),
                    (_, _, Some(r)) => GitRef::Rev(r),
                    _ => GitRef::DefaultBranch,
                };
                DependencySource::Git { git, reference }
            }
            (None, Some(url), None) => {
                if refs > 0 {
                    return Err(
                        "`tag`, `branch` and `rev` are only used with `git` dependencies".into(),
                    );
                }
                if let Some(sha) = &raw.sha256
                    && !(sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()))
                {
                    return Err(format!("`sha256` must be 64 hex characters, got `{sha}`"));
                }
                DependencySource::Url {
                    url,
                    sha256: raw.sha256.map(|s| s.to_ascii_lowercase()),
                }
            }
            (None, None, Some(path)) => {
                if refs > 0 || raw.sha256.is_some() {
                    return Err("`path` dependencies take no other keys".into());
                }
                DependencySource::Path { path }
            }
            _ => return Err("a dependency needs exactly one of `git`, `url` or `path`".into()),
        };
        Ok(Dependency { source, cmake_args })
    }
}

impl From<&Dependency> for Raw {
    fn from(dep: &Dependency) -> Self {
        let mut raw = match dep.source.clone() {
            DependencySource::Git { git, reference } => {
                let mut raw = Raw {
                    git: Some(git),
                    ..Raw::default()
                };
                match reference {
                    GitRef::DefaultBranch => {}
                    GitRef::Tag(t) => raw.tag = Some(t),
                    GitRef::Branch(b) => raw.branch = Some(b),
                    GitRef::Rev(r) => raw.rev = Some(r),
                }
                raw
            }
            DependencySource::Url { url, sha256 } => Raw {
                url: Some(url),
                sha256,
                ..Raw::default()
            },
            DependencySource::Path { path } => Raw {
                path: Some(path),
                ..Raw::default()
            },
        };
        raw.cmake_args = dep.cmake_args.clone();
        raw
    }
}

impl<'de> Deserialize<'de> for Dependency {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match toml::Value::deserialize(d)? {
            toml::Value::String(v) => Err(D::Error::custom(format!(
                "version requirement \"{v}\" needs the package registry, which is not available \
                 yet; use {{ git = \"...\" }}, {{ url = \"...\" }} or {{ path = \"...\" }}"
            ))),
            table @ toml::Value::Table(_) => {
                let raw: Raw = table.try_into().map_err(D::Error::custom)?;
                Dependency::try_from(raw).map_err(D::Error::custom)
            }
            _ => Err(D::Error::custom(
                "expected a table such as { git = \"...\", tag = \"...\" }",
            )),
        }
    }
}

impl Serialize for Dependency {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Raw::from(self).serialize(s)
    }
}
