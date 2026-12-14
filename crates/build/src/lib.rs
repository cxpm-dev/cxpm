//! Build planning for cxpm.
//!
//! - [`BuildConfig`]: what the user asked for, independent of any backend.
//! - [`translate`]: turns a `BuildConfig` into compiler and linker flags for the native backend.
//! - [`plan`]: expands source globs into a [`Plan`] (the only part that reads the filesystem).
//! - [`generate_ninja`]: turns a `Plan` into a `build.ninja` file (pure).
//! - [`cmake`]: the CMake backend, for CMake dependencies and projects.

pub mod cmake;
mod config;
mod native;
mod ninja;
mod plan;
mod shell;

pub use config::{BuildConfig, Link, Profile};
pub use native::{Flags, translate};
pub use ninja::generate as generate_ninja;
pub use plan::{
    Invocation, Plan, PlanError, PlannedTarget, Prebuilt, TargetKind, TargetSpec, c_compiler,
    is_c_source, old_c_flags, path_text, plan,
};
