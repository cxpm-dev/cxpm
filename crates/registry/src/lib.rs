//! The cxpm package index.
//!
//! One TOML file per package (`<name>.toml`), listing its published versions:
//! where to download each one, its checksum, CMake options, and the registry
//! packages it depends on.
//!
//! The index comes from a directory (`$CXPM_REGISTRY`, or the downloaded copy
//! of `registry/index/`) and the built-in copy compiled from that folder,
//! merged with [`Registry::overlay`].

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

mod builtin {
    include!(concat!(env!("OUT_DIR"), "/builtin.rs"));
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    /// Name for CMake's `find_package` (used by `cxpm export cmake`).
    #[serde(default, rename = "cmake-package")]
    pub cmake_package: Option<String>,
    /// Imported targets to link, e.g. `["fmt::fmt"]`.
    #[serde(default, rename = "cmake-targets")]
    pub cmake_targets: Vec<String>,
    /// Extra `find_package` arguments, e.g. `["CONFIG", "COMPONENTS", "static"]`.
    #[serde(default, rename = "cmake-find-args")]
    pub cmake_find_args: Vec<String>,
    /// The oldest cxpm the recipe works with (`cxpm = "1.0.0"`): older ones
    /// skip it, as they skip fields they don't know.
    #[serde(default)]
    pub cxpm: Option<String>,
    /// System libraries the package needs (for example X11 and Wayland
    /// headers on Linux), so cxpm can tell users what to install.
    #[serde(default)]
    pub system: System,
    #[serde(rename = "version")]
    pub versions: Vec<Release>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsSettings {
    /// Added after the version's `cmake-args`.
    #[serde(default, rename = "cmake-args")]
    pub cmake_args: Vec<String>,
    /// Dependencies this OS doesn't need (curl uses Windows' own TLS, not
    /// mbedtls). Still resolved and locked, so `cxpm.lock` is the same on
    /// every OS; just not built or linked, unless the project asks for them.
    #[serde(default)]
    pub without: Vec<String>,
    /// Set when this version doesn't build on this OS: why, shown to users.
    #[serde(default)]
    pub unsupported: Option<String>,
    /// System libraries to link (`ws2_32`), for packages that can't say so
    /// themselves (header-only ones).
    #[serde(default)]
    pub link: Vec<String>,
    /// Compile definitions for code that uses the package (`__PRFCHWINTRIN_H`
    /// keeps SDL2's headers from redefining a clang built-in).
    #[serde(default)]
    pub defines: Vec<String>,
}

/// System requirements, per OS (`[system.linux]`). Only Linux needs them so
/// far: macOS and Windows ship these libraries with the OS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct System {
    #[serde(default)]
    pub linux: Option<SystemLibs>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemLibs {
    /// pkg-config names that must be present (`pkg-config --exists`).
    #[serde(rename = "pkg-config")]
    pub pkg_config: Vec<String>,
    /// Packages that provide them, per package manager.
    #[serde(default)]
    pub apt: Option<String>,
    #[serde(default)]
    pub dnf: Option<String>,
    #[serde(default)]
    pub pacman: Option<String>,
}

impl Package {
    /// What goes in `find_package(...)` before `REQUIRED` is added: the
    /// package name, then any extra arguments (`ZLIB CONFIG COMPONENTS static`),
    /// the release's own if it has them (SFML 2 and 3 name components differently).
    pub fn cmake_find(&self, release: Option<&Release>) -> Option<String> {
        let name = self.cmake_package.as_ref()?;
        let args = match release {
            Some(r) if !r.cmake_find_args.is_empty() => &r.cmake_find_args,
            _ => &self.cmake_find_args,
        };
        Some(
            std::iter::once(name.as_str())
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub url: Option<String>,
    /// Other places with the very same file (same checksum), tried in order
    /// when `url` doesn't answer.
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// Instead of `sha256` (vcpkg records SHA-512s; the importer reuses them).
    #[serde(default)]
    pub sha512: Option<String>,
    #[serde(default)]
    pub git: Option<String>,
    #[serde(default)]
    pub rev: Option<String>,
    #[serde(default, rename = "cmake-args")]
    pub cmake_args: Vec<String>,
    /// Instead of the package's `cmake-find-args`, for this version.
    #[serde(default, rename = "cmake-find-args")]
    pub cmake_find_args: Vec<String>,
    /// Extra settings for one OS (`[version.windows]`, `.macos`, `.linux`),
    /// e.g. a different TLS library. They don't change the dependencies, so
    /// `cxpm.lock` is the same on every OS.
    #[serde(default)]
    pub windows: Option<OsSettings>,
    #[serde(default)]
    pub macos: Option<OsSettings>,
    #[serde(default)]
    pub linux: Option<OsSettings>,
    /// Windows with MinGW (gcc): applied after `[version.windows]`.
    #[serde(default)]
    pub mingw: Option<OsSettings>,
    /// Windows with clang + the Visual Studio libraries: after `[version.windows]`.
    #[serde(default)]
    pub msvc: Option<OsSettings>,
    /// The folder inside the download to use as the package (its
    /// `CMakeLists.txt` or headers), e.g. `build/cmake`. `/`-separated.
    #[serde(default)]
    pub subdir: Option<String>,
    /// For libraries without a usable build system: source globs that cxpm
    /// compiles itself (like a cxpm library), relative to the package folder.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Include folders for `sources` (default: the package folder).
    #[serde(default)]
    pub include: Vec<String>,
    /// Other registry packages, name -> version requirement.
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
}

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("registry file {file}: {message}")]
    Invalid { file: String, message: String },
    #[error("reading registry {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Registry {
    packages: BTreeMap<String, Package>,
    /// Files a lenient load skipped (written for a newer cxpm): name, reason.
    skipped: BTreeMap<String, String>,
    /// `headers.txt`: an include (`raylib.h`) or folder (`fmt/`) -> package.
    headers: BTreeMap<String, String>,
}

/// The file next to the recipes that maps includes to packages.
pub const HEADERS_FILE: &str = "headers.txt";

/// `<include or folder/> <package>` lines; `#` starts a comment.
fn parse_headers(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some((parts.next()?.to_string(), parts.next()?.to_string()))
        })
        .collect()
}

/// When the built-in index was last changed (Unix seconds; 0 if unknown).
pub const BUILTIN_TIME: u64 = builtin::TIME;

impl Registry {
    /// The index compiled into this binary.
    pub fn builtin() -> Registry {
        let mut r = Self::from_files(
            builtin::BUILTIN
                .iter()
                .map(|(n, t)| (n.to_string(), t.to_string())),
        )
        .expect("the built-in index is validated by tests");
        r.headers = parse_headers(builtin::HEADERS);
        r
    }

    /// The registry package an `#include` belongs to (`raylib.h` -> raylib,
    /// `fmt/core.h` -> fmt), if `headers.txt` knows it and the package exists.
    pub fn package_for_include(&self, include: &str) -> Option<&str> {
        let include = include.replace('\\', "/");
        let exact = self.headers.get(&include);
        let folder = self
            .headers
            .iter()
            .filter(|(k, _)| k.ends_with('/') && include.starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, v)| v);
        exact
            .or(folder)
            .map(String::as_str)
            .filter(|p| self.packages.contains_key(*p))
    }

    /// The registry package `find_package(<name>)` finds: its recipe's
    /// `cmake-package` (exact, then ignoring case), or for packages cxpm
    /// generates (no `cmake-package`), the recipe name.
    pub fn package_for_cmake(&self, name: &str) -> Option<&str> {
        let find = |f: &dyn Fn(&Package) -> bool| {
            self.packages
                .values()
                .find(|p| f(p))
                .map(|p| p.name.as_str())
        };
        find(&|p| p.cmake_package.as_deref() == Some(name))
            .or_else(|| {
                find(&|p| {
                    p.cmake_package
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case(name))
                })
            })
            .or_else(|| find(&|p| p.cmake_package.is_none() && p.name.eq_ignore_ascii_case(name)))
    }

    /// Read `headers.txt` in `dir`, if there is one.
    fn with_headers_from(mut self, dir: &Path) -> Registry {
        if let Ok(text) = fs::read_to_string(dir.join(HEADERS_FILE)) {
            self.headers = parse_headers(&text);
        }
        self
    }

    /// Every `*.toml` file in `dir`.
    pub fn from_dir(dir: &Path) -> Result<Registry, RegistryError> {
        let io = |source| RegistryError::Io {
            path: dir.display().to_string(),
            source,
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(dir).map_err(io)? {
            let path = entry.map_err(io)?.path();
            if path.extension().is_some_and(|e| e == "toml") {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                files.push((name, fs::read_to_string(&path).map_err(io)?));
            }
        }
        Ok(Self::from_files(files.into_iter())?.with_headers_from(dir))
    }

    /// Like [`Registry::from_dir`], but files that don't parse or validate are
    /// skipped and remembered ([`Registry::skipped`]): a downloaded index may
    /// use recipe fields this cxpm doesn't know yet.
    pub fn from_dir_lenient(dir: &Path) -> Result<Registry, RegistryError> {
        let io = |source| RegistryError::Io {
            path: dir.display().to_string(),
            source,
        };
        let mut registry = Registry::default();
        let mut paths: Vec<_> = fs::read_dir(dir)
            .map_err(io)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        paths.sort();
        for path in paths {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).map_err(io)?;
            match Self::from_files(std::iter::once((name.clone(), text))) {
                Ok(one) => registry.packages.extend(one.packages),
                Err(e) => {
                    registry.skipped.insert(name, e.to_string());
                }
            }
        }
        Ok(registry.with_headers_from(dir))
    }

    /// Merge `newer` on top: its packages replace these, keeping versions only
    /// this one has (so old lockfiles still find their recipes).
    pub fn overlay(mut self, newer: Registry) -> Registry {
        for (name, mut pkg) in newer.packages {
            if let Some(old) = self.packages.remove(&name) {
                for r in old.versions {
                    if !pkg.versions.iter().any(|n| n.version == r.version) {
                        pkg.versions.push(r);
                    }
                }
            }
            self.skipped.remove(&name);
            self.packages.insert(name, pkg);
        }
        for (name, why) in newer.skipped {
            self.skipped.entry(name).or_insert(why);
        }
        self.headers.extend(newer.headers);
        self
    }

    /// Why the package file `name` was skipped, if it was (see
    /// [`Registry::from_dir_lenient`]). It can be skipped and still be in the
    /// index through an older copy.
    pub fn skipped(&self, name: &str) -> Option<&str> {
        self.skipped.get(name).map(String::as_str)
    }

    fn from_files(
        files: impl Iterator<Item = (String, String)>,
    ) -> Result<Registry, RegistryError> {
        let mut packages = BTreeMap::new();
        for (file, text) in files {
            let invalid = |message: String| RegistryError::Invalid {
                file: format!("{file}.toml"),
                message,
            };
            let pkg: Package = toml::from_str(&text).map_err(|e| invalid(e.to_string()))?;
            if pkg.name != file {
                return Err(invalid(format!(
                    "name `{}` must match the file name",
                    pkg.name
                )));
            }
            if let Some(min) = &pkg.cxpm {
                let min = semver::Version::parse(min)
                    .map_err(|e| invalid(format!("cxpm = \"{min}\": {e}")))?;
                let this = semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("version");
                if min > this {
                    return Err(invalid(format!("needs cxpm {min} or newer")));
                }
            }
            for r in &pkg.versions {
                r.validate()
                    .map_err(|m| invalid(format!("version {}: {m}", r.version)))?;
            }
            packages.insert(pkg.name.clone(), pkg);
        }
        Ok(Registry {
            packages,
            skipped: BTreeMap::new(),
            headers: BTreeMap::new(),
        })
    }

    pub fn get(&self, name: &str) -> Option<&Package> {
        self.packages.get(name)
    }

    pub fn len(&self) -> usize {
        self.packages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }

    /// Packages whose name or description contains `term` (case-insensitive).
    pub fn search(&self, term: &str) -> Vec<&Package> {
        let term = term.to_lowercase();
        self.packages
            .values()
            .filter(|p| {
                p.name.to_lowercase().contains(&term)
                    || p.description.to_lowercase().contains(&term)
            })
            .collect()
    }
}

impl Package {
    pub fn release(&self, version: &semver::Version) -> Option<&Release> {
        self.versions
            .iter()
            .find(|r| semver::Version::parse(&r.version).is_ok_and(|v| &v == version))
    }

    pub fn latest(&self) -> Option<semver::Version> {
        self.versions
            .iter()
            .filter_map(|r| semver::Version::parse(&r.version).ok())
            .max()
    }

    /// The newest release that fits `wanted` as a caret requirement (`2.6`:
    /// 2.6 or newer, below 3), or the newest of all if none does.
    pub fn latest_matching(&self, wanted: &str) -> Option<semver::Version> {
        let req = semver::VersionReq::parse(&format!("^{wanted}")).ok();
        self.versions
            .iter()
            .filter_map(|r| semver::Version::parse(&r.version).ok())
            .filter(|v| req.as_ref().is_some_and(|q| q.matches(v)))
            .max()
            .or_else(|| self.latest())
    }
}

impl Release {
    /// `cmake-args` for building on `platforms` (`["linux"]`, `["windows",
    /// "mingw"]`, ...): the common ones, then each platform's.
    pub fn cmake_args_for(&self, platforms: &[&str]) -> Vec<String> {
        let mut args = self.cmake_args.clone();
        args.extend(
            self.settings(platforms)
                .into_iter()
                .flat_map(|e| e.cmake_args.iter().cloned()),
        );
        args
    }

    /// Why this version doesn't build on `platforms`, if it doesn't.
    pub fn unsupported_on(&self, platforms: &[&str]) -> Option<&str> {
        self.settings(platforms)
            .into_iter()
            .find_map(|e| e.unsupported.as_deref())
    }

    /// Dependencies not needed on `platforms` (see [`OsSettings::without`]).
    pub fn without_for(&self, platforms: &[&str]) -> Vec<&String> {
        self.settings(platforms)
            .into_iter()
            .flat_map(|e| e.without.iter())
            .collect()
    }

    /// System libraries to link on `platforms`.
    pub fn link_for(&self, platforms: &[&str]) -> Vec<String> {
        self.settings(platforms)
            .into_iter()
            .flat_map(|e| e.link.iter().cloned())
            .collect()
    }

    /// Every platform's `defines`: (`windows`/`macos`/`linux`/`mingw`/`msvc`,
    /// define), for exports that cover all platforms at once.
    pub fn defines_by_platform(&self) -> Vec<(&'static str, String)> {
        self.by_platform(|s| &s.defines)
    }

    /// Every platform's own `cmake-args`, like [`Release::defines_by_platform`].
    pub fn cmake_args_by_platform(&self) -> Vec<(&'static str, String)> {
        self.by_platform(|s| &s.cmake_args)
    }

    /// Every platform's `link`, like [`Release::defines_by_platform`].
    pub fn link_by_platform(&self) -> Vec<(&'static str, String)> {
        self.by_platform(|s| &s.link)
    }

    fn by_platform(&self, list: fn(&OsSettings) -> &Vec<String>) -> Vec<(&'static str, String)> {
        [
            ("windows", &self.windows),
            ("macos", &self.macos),
            ("linux", &self.linux),
            ("mingw", &self.mingw),
            ("msvc", &self.msvc),
        ]
        .into_iter()
        .filter_map(|(p, s)| Some((p, s.as_ref()?)))
        .flat_map(|(p, s)| list(s).iter().map(move |v| (p, v.clone())))
        .collect()
    }

    /// `defines` for `platforms`, in order.
    pub fn defines_for(&self, platforms: &[&str]) -> Vec<String> {
        self.settings(platforms)
            .into_iter()
            .flat_map(|e| e.defines.iter().cloned())
            .collect()
    }

    fn settings(&self, platforms: &[&str]) -> Vec<&OsSettings> {
        platforms
            .iter()
            .filter_map(|p| match *p {
                "windows" => self.windows.as_ref(),
                "macos" => self.macos.as_ref(),
                "linux" => self.linux.as_ref(),
                "mingw" => self.mingw.as_ref(),
                "msvc" => self.msvc.as_ref(),
                _ => None,
            })
            .collect()
    }

    pub fn semver(&self) -> semver::Version {
        semver::Version::parse(&self.version).expect("validated on load")
    }

    pub fn dependency_reqs(&self) -> Vec<(String, semver::VersionReq)> {
        self.dependencies
            .iter()
            .map(|(n, r)| {
                (
                    n.clone(),
                    semver::VersionReq::parse(r).expect("validated on load"),
                )
            })
            .collect()
    }

    fn validate(&self) -> Result<(), String> {
        semver::Version::parse(&self.version).map_err(|e| format!("bad version: {e}"))?;
        for (name, req) in &self.dependencies {
            semver::VersionReq::parse(req).map_err(|e| format!("dependency `{name}`: {e}"))?;
        }
        match (&self.url, &self.sha256, &self.git, &self.rev) {
            (Some(_), Some(sha), None, None) => {
                if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("sha256 must be 64 hex characters".into());
                }
            }
            (Some(_), None, None, None) if self.sha512.is_some() => {
                let sha = self.sha512.as_deref().unwrap_or_default();
                if sha.len() != 128 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("sha512 must be 128 hex characters".into());
                }
            }
            (None, None, Some(_), Some(rev)) => {
                if rev.len() != 40 || !rev.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("rev must be a full 40-character commit hash".into());
                }
            }
            _ => {
                return Err("needs either `url` + `sha256` (or `sha512`), or `git` + `rev`".into());
            }
        }
        if !self.mirrors.is_empty() && self.url.is_none() {
            return Err("`mirrors` needs a `url`".into());
        }
        for settings in [
            &self.windows,
            &self.macos,
            &self.linux,
            &self.mingw,
            &self.msvc,
        ]
        .into_iter()
        .flatten()
        {
            for name in &settings.without {
                if !self.dependencies.contains_key(name) {
                    return Err(format!(
                        "`without` names `{name}`, which isn't a dependency"
                    ));
                }
            }
        }
        if !self.include.is_empty() && self.sources.is_empty() {
            return Err(
                "`include` needs `sources` (cxpm only builds libraries it has sources for)".into(),
            );
        }
        if let Some(sub) = &self.subdir {
            let parts: Vec<&str> = sub.split('/').collect();
            if sub.is_empty()
                || sub.starts_with('/')
                || sub.contains(['\\', ':'])
                || parts
                    .iter()
                    .any(|p| p.is_empty() || *p == "." || *p == "..")
            {
                return Err(format!(
                    "subdir `{sub}` must be a relative folder like `build/cmake`"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(files: &[(&str, &str)]) -> Result<Registry, RegistryError> {
        Registry::from_files(files.iter().map(|(n, t)| (n.to_string(), t.to_string())))
    }

    const SHA: &str = "6cb1e6d37bdcb756dbbe59be438790db409cdb4868c66e888d5df9f13f7c027f";

    fn pkg(name: &str, version_block: &str) -> String {
        format!(
            "name = \"{name}\"\ndescription = \"A {name} library\"\n\n[[version]]\n{version_block}\n"
        )
    }

    #[test]
    fn recipes_can_need_a_newer_cxpm() {
        let block =
            format!("version = \"1.0.0\"\nurl = \"https://x/y.tar.gz\"\nsha256 = \"{SHA}\"");
        let ok = format!(
            "cxpm = \"{}\"\n{}",
            env!("CARGO_PKG_VERSION"),
            pkg("a", &block)
        );
        assert!(load(&[("a", &ok)]).is_ok());
        let newer = format!("cxpm = \"99.0.0\"\n{}", pkg("a", &block));
        let err = load(&[("a", &newer)]).unwrap_err().to_string();
        assert!(err.contains("needs cxpm 99.0.0 or newer"), "{err}");
        let bad = format!("cxpm = \"soon\"\n{}", pkg("a", &block));
        assert!(load(&[("a", &bad)]).is_err());
    }

    #[test]
    fn builtin_index_is_valid() {
        let r = Registry::builtin();
        assert!(!r.is_empty());
        for p in r.packages.values() {
            assert!(!p.description.is_empty(), "{} needs a description", p.name);
            assert!(p.latest().is_some());
            // Header-only recipes without a CMake package get a generated one;
            // a package without targets has them discovered when built.
            assert!(
                p.cmake_package.is_some() || p.cmake_targets.is_empty(),
                "{}: cmake-targets needs cmake-package",
                p.name
            );
        }
    }

    #[test]
    fn url_and_git_releases() {
        let r = load(&[
            (
                "a",
                &pkg(
                    "a",
                    &format!(
                        "version = \"1.0.0\"\nurl = \"https://x/a.tgz\"\nsha256 = \"{SHA}\"\ndependencies = {{ b = \"^2\" }}"
                    ),
                ),
            ),
            (
                "b",
                &pkg("b", &format!("version = \"2.1.0\"\ngit = \"https://x/b\"\nrev = \"{}\"", "a".repeat(40))),
            ),
        ])
        .unwrap();
        let a = r.get("a").unwrap();
        assert_eq!(a.latest().unwrap().to_string(), "1.0.0");
        let release = a.release(&"1.0.0".parse().unwrap()).unwrap();
        assert_eq!(release.dependency_reqs()[0].0, "b");
        assert!(r.get("b").unwrap().versions[0].git.is_some());
    }

    #[test]
    fn invalid_files_are_rejected_with_the_file_name() {
        let cases = [
            (
                "a",
                pkg("other", "version = \"1.0.0\""),
                "must match the file name",
            ),
            ("a", pkg("a", "version = \"one\""), "bad version"),
            ("a", pkg("a", "version = \"1.0.0\""), "needs either"),
            (
                "a",
                pkg("a", "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"00\""),
                "64 hex",
            ),
            (
                "a",
                pkg("a", "version = \"1.0.0\"\ngit = \"x\"\nrev = \"main\""),
                "40-character",
            ),
            (
                "a",
                pkg("a", "version = \"1.0.0\"\nurl = \"x\"\nsha512 = \"00\""),
                "128 hex",
            ),
            (
                "a",
                pkg(
                    "a",
                    &format!(
                        "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\ndependencies = {{ b = \"!!\" }}"
                    ),
                ),
                "dependency `b`",
            ),
            ("a", pkg("a", "version = \"1.0.0\"\nurll = \"x\""), "urll"),
            (
                "a",
                pkg(
                    "a",
                    &format!(
                        "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\nsubdir = \"../x\""
                    ),
                ),
                "subdir",
            ),
            (
                "a",
                pkg(
                    "a",
                    &format!(
                        "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\ninclude = [\"inc\"]"
                    ),
                ),
                "`include` needs `sources`",
            ),
        ];
        for (file, text, expected) in cases {
            let err = load(&[(file, &text)]).unwrap_err().to_string();
            assert!(err.contains("a.toml"), "{err}");
            assert!(err.contains(expected), "{expected}: {err}");
        }
    }

    #[test]
    fn os_specific_cmake_args_come_after_the_common_ones() {
        let r = load(&[(
            "curl",
            &pkg(
                "curl",
                &format!(
                    "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\ncmake-args = [\"-DA=1\"]\n\n\
                     [version.windows]\ncmake-args = [\"-DTLS=schannel\"]\n"
                ),
            ),
        )])
        .unwrap();
        let release = &r.get("curl").unwrap().versions[0];
        assert_eq!(
            release.cmake_args_for(&["windows"]),
            ["-DA=1", "-DTLS=schannel"]
        );
        assert_eq!(release.cmake_args_for(&["linux"]), ["-DA=1"]);
    }

    #[test]
    fn a_release_can_name_its_own_find_package_components() {
        let text = format!(
            "name = \"sfml\"\ndescription = \"x\"\ncmake-package = \"SFML\"\n\
             cmake-find-args = [\"COMPONENTS\", \"Graphics\"]\n\n\
             [[version]]\nversion = \"3.1.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\n\n\
             [[version]]\nversion = \"2.6.2\"\nurl = \"x\"\nsha256 = \"{SHA}\"\n\
             cmake-find-args = [\"COMPONENTS\", \"graphics\"]\n"
        );
        let r = load(&[("sfml", &text)]).unwrap();
        let p = r.get("sfml").unwrap();
        let v = |s: &str| p.release(&s.parse().unwrap());
        assert_eq!(
            p.cmake_find(v("3.1.0")).unwrap(),
            "SFML COMPONENTS Graphics"
        );
        assert_eq!(
            p.cmake_find(v("2.6.2")).unwrap(),
            "SFML COMPONENTS graphics"
        );
        assert_eq!(p.cmake_find(None).unwrap(), "SFML COMPONENTS Graphics");
        assert_eq!(p.latest_matching("2.6").unwrap().to_string(), "2.6.2");
        assert_eq!(p.latest_matching("2").unwrap().to_string(), "2.6.2");
        assert_eq!(p.latest_matching("3").unwrap().to_string(), "3.1.0");
        assert_eq!(p.latest_matching("4").unwrap().to_string(), "3.1.0");
        assert_eq!(p.latest_matching("x").unwrap().to_string(), "3.1.0");
    }

    #[test]
    fn mingw_settings_add_to_windows_ones() {
        let r = load(&[(
            "net",
            &pkg(
                "net",
                &format!(
                    "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\n\n\
                     [version.windows]\nlink = [\"ws2_32\"]\n\n\
                     [version.mingw]\nlink = [\"mswsock\"]\nunsupported = \"why\"\n"
                ),
            ),
        )])
        .unwrap();
        let release = &r.get("net").unwrap().versions[0];
        assert_eq!(release.link_for(&["windows"]), ["ws2_32"]);
        assert_eq!(
            release.link_for(&["windows", "mingw"]),
            ["ws2_32", "mswsock"]
        );
        assert_eq!(release.unsupported_on(&["windows"]), None);
        assert_eq!(release.unsupported_on(&["windows", "mingw"]), Some("why"));
        // clang + Visual Studio gets [version.windows] but not [version.mingw].
        assert_eq!(release.unsupported_on(&["windows", "msvc"]), None);
    }

    #[test]
    fn without_names_a_dependency() {
        let block = |without: &str| {
            format!(
                "version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"\ndependencies = {{ tls = \"^1\" }}\n\n\
                 [version.windows]\nwithout = [\"{without}\"]\n"
            )
        };
        let r = load(&[("curl", &pkg("curl", &block("tls")))]).unwrap();
        let release = &r.get("curl").unwrap().versions[0];
        assert_eq!(release.without_for(&["windows"]), ["tls"]);
        assert!(release.without_for(&["linux"]).is_empty());
        let err = load(&[("curl", &pkg("curl", &block("other")))]).unwrap_err();
        assert!(err.to_string().contains("isn't a dependency"), "{err}");
    }

    #[test]
    fn search_matches_names_and_descriptions() {
        let block = format!("version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"");
        let r = load(&[("fmt", &pkg("fmt", &block)), ("json", &pkg("json", &block))]).unwrap();
        let names = |t| {
            r.search(t)
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("FMT"), ["fmt"]);
        assert_eq!(names("library"), ["fmt", "json"]);
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn from_dir_reads_toml_files() {
        let tmp = tempfile::tempdir().unwrap();
        let block = format!("version = \"1.0.0\"\nurl = \"x\"\nsha256 = \"{SHA}\"");
        fs::write(tmp.path().join("fmt.toml"), pkg("fmt", &block)).unwrap();
        fs::write(tmp.path().join("README.md"), "ignored").unwrap();
        let r = Registry::from_dir(tmp.path()).unwrap();
        assert_eq!(r.len(), 1);
    }

    fn release(version: &str, sha: char) -> String {
        format!(
            "version = \"{version}\"\nurl = \"https://x/{version}.tgz\"\nsha256 = \"{}\"",
            sha.to_string().repeat(64)
        )
    }

    #[test]
    fn lenient_load_skips_files_for_a_newer_cxpm() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a.toml"), pkg("a", &release("1.0.0", 'a'))).unwrap();
        let future = pkg("b", &format!("{}\nfuture-field = 1", release("1.0.0", 'b')));
        fs::write(tmp.path().join("b.toml"), future).unwrap();
        assert!(Registry::from_dir(tmp.path()).is_err());
        let r = Registry::from_dir_lenient(tmp.path()).unwrap();
        assert!(r.get("a").is_some());
        assert!(r.get("b").is_none());
        assert!(r.skipped("b").unwrap().contains("future-field"));
        assert!(r.skipped("a").is_none());
    }

    #[test]
    fn overlay_prefers_newer_and_keeps_old_versions() {
        let old = load(&[
            ("a", &pkg("a", &release("1.0.0", 'a'))),
            ("b", &pkg("b", &release("1.0.0", 'b'))),
        ])
        .unwrap();
        let newer = load(&[(
            "a",
            &format!(
                "{}\n[[version]]\n{}\n",
                pkg("a", &release("1.0.0", 'c')),
                release("2.0.0", 'd')
            ),
        )])
        .unwrap();
        let mut newer_skipped = newer.clone();
        newer_skipped.skipped.insert("b".into(), "future".into());
        newer_skipped.skipped.insert("c".into(), "future".into());

        let r = old.overlay(newer_skipped);
        let a = r.get("a").unwrap();
        assert_eq!(a.latest().unwrap().to_string(), "2.0.0");
        let one = a.release(&"1.0.0".parse().unwrap()).unwrap();
        assert!(
            one.sha256.as_deref().unwrap().starts_with('c'),
            "newer recipe wins"
        );
        assert_eq!(a.versions.len(), 2);
        assert!(
            r.get("b").is_some(),
            "old copy still serves a skipped package"
        );
        assert_eq!(r.skipped("b"), Some("future"));
        assert_eq!(r.skipped("c"), Some("future"));

        // A package only in the older index keeps its versions too.
        let only_old = load(&[("a", &pkg("a", &release("0.9.0", 'e')))]).unwrap();
        let r = only_old.overlay(newer);
        assert_eq!(r.get("a").unwrap().versions.len(), 3);
    }

    #[test]
    fn includes_map_to_packages() {
        let r = Registry::builtin();
        assert_eq!(r.package_for_include("raylib.h"), Some("raylib"));
        assert_eq!(r.package_for_include("fmt/core.h"), Some("fmt"));
        assert_eq!(
            r.package_for_include("nlohmann/json.hpp"),
            Some("nlohmann-json")
        );
        // The longest match wins: gsl-lite's header is inside ms-gsl's folder.
        assert_eq!(r.package_for_include("gsl/gsl-lite.hpp"), Some("gsl-lite"));
        assert_eq!(r.package_for_include("gsl/span"), Some("ms-gsl"));
        assert_eq!(r.package_for_include("player.h"), None);
        assert_eq!(r.package_for_include("fmt"), None);
        // Every entry names a package in the registry.
        for (include, package) in &r.headers {
            assert!(
                r.get(package).is_some(),
                "headers.txt: {include} -> unknown {package}"
            );
        }
    }

    #[test]
    fn mirrors_need_a_url() {
        let recipe = |source: &str| {
            let text = format!("name = \"x\"\n[[version]]\nversion = \"1.0.0\"\n{source}");
            Registry::from_files(std::iter::once(("x".to_string(), text)))
        };
        let mirrors = "mirrors = [\"https://b/x.tar.gz\"]\n";
        let sha = "0".repeat(64);
        let r = recipe(&format!(
            "url = \"https://a/x.tar.gz\"\nsha256 = \"{sha}\"\n{mirrors}"
        ))
        .unwrap();
        assert_eq!(
            r.get("x").unwrap().versions[0].mirrors,
            ["https://b/x.tar.gz"]
        );
        let rev = "0".repeat(40);
        let err = recipe(&format!(
            "git = \"https://a/x\"\nrev = \"{rev}\"\n{mirrors}"
        ))
        .unwrap_err();
        assert!(err.to_string().contains("`mirrors` needs a `url`"), "{err}");
    }

    #[test]
    fn cmake_names_map_to_packages() {
        let r = Registry::builtin();
        assert_eq!(r.package_for_cmake("SDL3"), Some("sdl3"));
        assert_eq!(r.package_for_cmake("fmt"), Some("fmt"));
        assert_eq!(r.package_for_cmake("raylib"), Some("raylib"));
        assert_eq!(r.package_for_cmake("EnTT"), Some("entt"));
        assert_eq!(r.package_for_cmake("nlohmann_json"), Some("nlohmann-json"));
        assert_eq!(r.package_for_cmake("glfw3"), Some("glfw"));
        // Generated packages are named after the recipe.
        assert_eq!(r.package_for_cmake("stb"), Some("stb"));
        assert_eq!(r.package_for_cmake("OpenGL"), None);
        assert_eq!(r.package_for_cmake("Boost"), Some("boost"));
        assert_eq!(r.package_for_cmake("Qt6"), None);
        // No recipe claims a generic folder name as its package.
        assert!(
            r.packages
                .values()
                .all(|p| p.cmake_package.as_deref() != Some("cmake"))
        );
    }
}
