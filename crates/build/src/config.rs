/// What the user asked for. Every backend reads the same `BuildConfig` and
/// translates it into its own flags, so a flag means the same thing whichever
/// backend you pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildConfig {
    pub profile: Profile,
    pub link: Link,
    pub lto: bool,
    /// C++ standard, e.g. `c++20`.
    pub std: String,
    /// Debug builds use AddressSanitizer + UndefinedBehaviorSanitizer.
    /// The caller turns this off where sanitizers aren't available.
    pub sanitize: bool,
    /// Passed through to the backend unchanged (everything after `--`).
    pub extra_args: Vec<String>,
    /// Windows with MinGW (gcc, or clang targeting `windows-gnu`) instead of
    /// clang with the Visual Studio libraries: GNU tools and libraries.
    pub mingw: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Debug,
    Release,
}

impl Profile {
    pub fn dir_name(self) -> &'static str {
        match self {
            Profile::Debug => "debug",
            Profile::Release => "release",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Dynamic,
    Static,
}
