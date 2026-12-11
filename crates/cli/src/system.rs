//! System libraries a registry package needs (`[system.linux]` in its
//! recipe): warn before building when they seem to be missing, with the
//! command that installs them. Only a warning: some packages (SDL) build
//! without them and just leave features out.

use crate::doctor::Manager;
use cxpm_registry::SystemLibs;
use std::process::Command;

/// The warning for `package`, or `None` when nothing is missing (or
/// pkg-config isn't there to tell).
pub fn check(package: &str, libs: &SystemLibs) -> Option<String> {
    let missing: Vec<&str> = libs
        .pkg_config
        .iter()
        .map(String::as_str)
        .filter(|name| {
            Command::new("pkg-config")
                .args(["--exists", name])
                .status()
                .is_ok_and(|s| !s.success())
        })
        .collect();
    if missing.is_empty() {
        return None;
    }
    let os_release = std::fs::read_to_string("/etc/os-release").ok();
    let manager = Manager::detect(std::env::consts::OS, os_release.as_deref());
    Some(message(package, &missing, libs, manager))
}

/// The text of the warning. Pure, so it is tested.
pub fn message(
    package: &str,
    missing: &[&str],
    libs: &SystemLibs,
    manager: Option<Manager>,
) -> String {
    let install = match manager {
        Some(Manager::Apt) => libs.apt.as_ref().map(|p| format!("sudo apt install {p}")),
        Some(Manager::Dnf) => libs.dnf.as_ref().map(|p| format!("sudo dnf install {p}")),
        Some(Manager::Pacman) => libs
            .pacman
            .as_ref()
            .map(|p| format!("sudo pacman -S --needed {p}")),
        _ => None,
    };
    let mut text = format!(
        "  warning: `{package}` needs system libraries that seem to be missing: {}",
        missing.join(" ")
    );
    match install {
        Some(cmd) => text.push_str(&format!("\n           Install them with: {cmd}")),
        None => text
            .push_str("\n           Install their development packages with your package manager."),
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libs() -> SystemLibs {
        SystemLibs {
            pkg_config: vec!["x11".into(), "wayland-client".into()],
            apt: Some("xorg-dev libwayland-dev".into()),
            dnf: None,
            pacman: Some("libx11 wayland".into()),
        }
    }

    #[test]
    fn names_what_is_missing_and_how_to_install_it() {
        let text = message("glfw", &["x11"], &libs(), Some(Manager::Pacman));
        assert_eq!(
            text,
            "  warning: `glfw` needs system libraries that seem to be missing: x11\n           \
             Install them with: sudo pacman -S --needed libx11 wayland"
        );
        let text = message("glfw", &["x11"], &libs(), Some(Manager::Dnf));
        assert!(text.ends_with("with your package manager."), "{text}");
    }

    #[test]
    fn nothing_to_say_when_nothing_is_needed() {
        assert_eq!(check("x", &SystemLibs::default()), None);
    }
}
