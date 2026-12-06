//! The CMake backend: builds CMake-based dependencies, and whole projects
//! that set `backend = "cmake"`.

use crate::config::{BuildConfig, Link, Profile};
use crate::plan::Prebuilt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A dependency: always a static library, installed into a prefix.
    Dependency,
    /// The user's own project.
    Project,
}

#[derive(Debug, thiserror::Error)]
pub enum CmakeError {
    #[error(
        "`cmake` was not found on PATH. Install it (e.g. `sudo pacman -S cmake`, \
         `sudo apt install cmake`, `brew install cmake`)"
    )]
    NotFound,
    #[error("cmake failed for {0}")]
    Failed(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
}

/// Translate a [`BuildConfig`] into CMake configure arguments. Pure.
pub fn configure_args(
    cfg: &BuildConfig,
    role: Role,
    prefix_path: &[PathBuf],
    install_prefix: Option<&Path>,
) -> Vec<String> {
    let build_type = match cfg.profile {
        Profile::Debug => "Debug",
        Profile::Release => "Release",
    };
    let std = cfg.std.trim_start_matches("c++");
    let mut args = vec![
        "-G".to_string(),
        "Ninja".to_string(),
        format!("-DCMAKE_BUILD_TYPE={build_type}"),
        format!("-DCMAKE_CXX_STANDARD={std}"),
    ];
    if let Some(prefix) = install_prefix {
        args.push(format!("-DCMAKE_INSTALL_PREFIX={}", prefix.display()));
        args.push("-DCMAKE_INSTALL_LIBDIR=lib".into());
    }
    if !prefix_path.is_empty() {
        let joined: Vec<String> = prefix_path
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        args.push(format!("-DCMAKE_PREFIX_PATH={}", joined.join(";")));
    }
    if cfg.lto {
        args.push("-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON".into());
    }
    match role {
        Role::Dependency => args.extend([
            "-DBUILD_SHARED_LIBS=OFF".into(),
            "-DCMAKE_POSITION_INDEPENDENT_CODE=ON".into(),
            "-DBUILD_TESTING=OFF".into(),
        ]),
        Role::Project => {
            args.push("-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into());
            if cfg.link == Link::Static {
                args.push("-DCMAKE_EXE_LINKER_FLAGS=-static".into());
            }
            args.extend(cfg.extra_args.iter().cloned());
        }
    }
    args
}

/// Configure (only when the arguments changed), build, and optionally install.
/// CMake's output goes to stderr.
pub fn build(
    src: &Path,
    build_dir: &Path,
    args: &[String],
    install: bool,
) -> Result<(), CmakeError> {
    let io_err = |context: String| move |source| CmakeError::Io { context, source };
    fs::create_dir_all(build_dir).map_err(io_err(format!("creating {}", build_dir.display())))?;

    let stamp = build_dir.join(".cxpm-configure-args");
    let wanted = args.join("\n");
    let configured = build_dir.join("CMakeCache.txt").exists()
        && fs::read_to_string(&stamp).is_ok_and(|old| old == wanted);
    if !configured {
        run(
            Command::new("cmake")
                .arg("-S")
                .arg(src)
                .arg("-B")
                .arg(build_dir)
                .args(args),
            src,
        )?;
        fs::write(&stamp, &wanted).map_err(io_err(format!("writing {}", stamp.display())))?;
    }
    run(Command::new("cmake").arg("--build").arg(build_dir), src)?;
    if install {
        run(Command::new("cmake").arg("--install").arg(build_dir), src)?;
    }
    Ok(())
}

fn run(cmd: &mut Command, src: &Path) -> Result<(), CmakeError> {
    let status = cmd
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => CmakeError::NotFound,
            _ => CmakeError::Io {
                context: "running cmake".into(),
                source: e,
            },
        })?;
    if !status.success() {
        return Err(CmakeError::Failed(src.display().to_string()));
    }
    Ok(())
}

/// Headers and static libraries an installed dependency provides.
pub fn installed(prefix: &Path) -> Prebuilt {
    let include = prefix.join("include");
    let mut libs: Vec<PathBuf> = fs::read_dir(prefix.join("lib"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "a"))
        .collect();
    libs.sort();
    Prebuilt {
        includes: if include.is_dir() {
            vec![include]
        } else {
            vec![]
        },
        libs,
    }
}

/// A short hash identifying one build of a dependency. Anything that changes
/// the produced binaries must be one of the `parts`.
pub fn build_key(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> BuildConfig {
        BuildConfig {
            profile: Profile::Debug,
            link: Link::Dynamic,
            lto: false,
            std: "c++20".into(),
            extra_args: vec!["-DFOO=1".into()],
        }
    }

    #[test]
    fn dependency_args() {
        let c = BuildConfig {
            profile: Profile::Release,
            lto: true,
            ..cfg()
        };
        let args = configure_args(
            &c,
            Role::Dependency,
            &["/store/a".into(), "/store/b".into()],
            Some(Path::new("/store/prefix")),
        );
        insta::assert_debug_snapshot!(args);
    }

    #[test]
    fn project_args() {
        let c = BuildConfig {
            link: Link::Static,
            ..cfg()
        };
        insta::assert_debug_snapshot!(configure_args(&c, Role::Project, &[], None));
    }

    #[test]
    fn dependencies_ignore_passthrough_args() {
        let args = configure_args(&cfg(), Role::Dependency, &[], None);
        assert!(!args.contains(&"-DFOO=1".to_string()));
    }

    #[test]
    fn build_key_changes_with_any_part() {
        let a = build_key(&["fmt", "abc", "debug"]);
        assert_eq!(a.len(), 16);
        assert_eq!(a, build_key(&["fmt", "abc", "debug"]));
        assert_ne!(a, build_key(&["fmt", "abc", "release"]));
        assert_ne!(build_key(&["ab", "c"]), build_key(&["a", "bc"]));
    }

    #[test]
    fn installed_finds_headers_and_static_libs() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        fs::create_dir_all(prefix.join("include")).unwrap();
        fs::create_dir_all(prefix.join("lib/cmake")).unwrap();
        fs::write(prefix.join("lib/libb.a"), "").unwrap();
        fs::write(prefix.join("lib/liba.a"), "").unwrap();
        let p = installed(prefix);
        assert_eq!(p.includes, vec![prefix.join("include")]);
        assert_eq!(
            p.libs,
            vec![prefix.join("lib/liba.a"), prefix.join("lib/libb.a")]
        );
    }
}
