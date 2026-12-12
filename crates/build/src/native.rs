use crate::config::{BuildConfig, Link, Profile};

/// Compiler and linker flags for the native (gcc/clang-style) backend.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flags {
    pub cflags: Vec<String>,
    pub ldflags: Vec<String>,
}

/// Translate a backend-neutral [`BuildConfig`] into native compiler flags.
/// Pure function: one snapshot test per backend covers it.
pub fn translate(cfg: &BuildConfig) -> Flags {
    let mut f = Flags::default();
    f.cflags.push(format!("-std={}", cfg.std));
    match cfg.profile {
        Profile::Debug => {
            f.cflags.extend(["-O0".into(), "-g".into()]);
            // clang with the Visual Studio libraries writes the debugger's
            // .pdb file only when linking with -g; elsewhere it's harmless.
            f.ldflags.push("-g".into());
        }
        Profile::Release => f.cflags.extend(["-O2".into(), "-DNDEBUG".into()]),
    }
    if cfg.lto {
        f.cflags.push("-flto".into());
        f.ldflags.push("-flto".into());
    }
    if cfg.link == Link::Static {
        f.ldflags.push("-static".into());
    }
    // Catch memory errors and undefined behavior while developing. Not with
    // `-static`: the sanitizer runtimes can't be linked statically.
    if cfg.sanitize && cfg.profile == Profile::Debug && cfg.link != Link::Static {
        let sanitize = "-fsanitize=address,undefined".to_string();
        f.cflags
            .extend([sanitize.clone(), "-fno-omit-frame-pointer".into()]);
        f.ldflags.push(sanitize);
    }
    // Passthrough args go last so they can override anything above.
    f.cflags.extend(cfg.extra_args.iter().cloned());
    f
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
            sanitize: true,
            extra_args: vec![],
            mingw: false,
        }
    }

    #[test]
    fn debug_defaults() {
        insta::assert_debug_snapshot!(translate(&cfg()));
    }

    #[test]
    fn release_static_lto() {
        let c = BuildConfig {
            profile: Profile::Release,
            link: Link::Static,
            lto: true,
            ..cfg()
        };
        insta::assert_debug_snapshot!(translate(&c));
    }

    #[test]
    fn sanitizers_only_in_dynamic_debug_builds() {
        let has = |c: &BuildConfig| {
            let f = translate(c);
            let on = f.cflags.iter().any(|x| x.starts_with("-fsanitize"));
            assert_eq!(on, f.ldflags.iter().any(|x| x.starts_with("-fsanitize")));
            on
        };
        assert!(has(&cfg()));
        assert!(!has(&BuildConfig {
            sanitize: false,
            ..cfg()
        }));
        assert!(!has(&BuildConfig {
            profile: Profile::Release,
            ..cfg()
        }));
        assert!(!has(&BuildConfig {
            link: Link::Static,
            ..cfg()
        }));
    }

    #[test]
    fn extra_args_come_last() {
        let c = BuildConfig {
            extra_args: vec!["-O3".into(), "-Wall".into()],
            mingw: false,
            ..cfg()
        };
        let f = translate(&c);
        assert_eq!(&f.cflags[f.cflags.len() - 2..], ["-O3", "-Wall"]);
    }
}
