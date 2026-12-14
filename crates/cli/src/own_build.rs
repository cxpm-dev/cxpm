//! A cloned repo without cxpm.toml or CMakeLists.txt that brings its own
//! build (a `nob.c`, a Makefile, a `build.sh`): run that build, then find the
//! programs it made. Its author made it work; guessing the sources is the
//! fallback when it can't run here or fails.

use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum OwnBuild {
    /// tsoding-style `nob.c`: compile it, run it.
    Nob,
    Make,
    /// `build.sh` (Linux and macOS only).
    Script,
}

impl OwnBuild {
    pub fn describe(self) -> &'static str {
        match self {
            OwnBuild::Nob => "its own build program (nob.c)",
            OwnBuild::Make => "its Makefile",
            OwnBuild::Script => "its build.sh",
        }
    }
}

/// The repo's own build, if `dir` has one cxpm runs. CMake projects and
/// autotools (`configure` makes the Makefile) are left out.
pub fn detect(dir: &Path) -> Option<OwnBuild> {
    let has = |f: &str| dir.join(f).is_file();
    if has("CMakeLists.txt") || has("configure") || has("configure.ac") {
        None
    } else if has("nob.c") {
        Some(OwnBuild::Nob)
    } else if let Some(file) = ["GNUmakefile", "makefile", "Makefile"]
        .into_iter()
        .find(|f| has(f))
    {
        // A default target that also starts the program (`./main` after the
        // compile) would keep `cxpm build` waiting on it: build directly.
        let text = fs::read_to_string(dir.join(file)).unwrap_or_default();
        (!default_target_runs_program(&text)).then_some(OwnBuild::Make)
    } else if has("build.sh") && !cfg!(windows) {
        Some(OwnBuild::Script)
    } else {
        None
    }
}

/// Whether the Makefile's first target runs a program from its folder
/// (`./main`, `./$(TARGET)`) in its recipe.
fn default_target_runs_program(makefile: &str) -> bool {
    let mut lines = makefile.lines();
    let found = lines.by_ref().any(|l| {
        let rule = l.split('#').next().unwrap_or("");
        !l.starts_with(['\t', '.', ' ', '#']) && rule.contains(':') && !rule.contains('=')
    });
    found
        && lines
            .take_while(|l| l.starts_with('\t') || l.trim().is_empty())
            .map(|l| l.trim().trim_start_matches(['@', '-']))
            .any(|cmd| cmd.starts_with("./") || cmd.starts_with(".\\"))
}

/// Run the build in `dir`; its output goes straight to the terminal.
pub fn run(kind: OwnBuild, dir: &Path) -> Result<()> {
    let path = env::var_os("PATH").unwrap_or_default();
    // cxpm's compilers, so a Makefile's `$(CC)` works on Windows too.
    let cxx = env::var("CXX").unwrap_or_else(|_| "c++".into());
    let cc = env::var("CC").unwrap_or_else(|_| cxpm_build::c_compiler(&cxx));
    let mut cmd = match kind {
        OwnBuild::Nob => {
            let exe = dir.join(format!("nob{}", env::consts::EXE_SUFFIX));
            let status = Command::new(&cc)
                .args(["-o", &exe.to_string_lossy(), "nob.c"])
                .stdout(std::io::stderr())
                .current_dir(dir)
                .status()
                .with_context(|| format!("running {cc}"))?;
            if !status.success() {
                bail!("compiling nob.c failed");
            }
            Command::new(exe)
        }
        OwnBuild::Make => Command::new(make_tool(&path).context("`make` isn't installed")?),
        OwnBuild::Script => {
            let mut c = Command::new("sh");
            c.arg("build.sh");
            c
        }
    };
    // Build output goes to stderr: stdout is the program's, for `cxpm run`.
    let status = cmd
        .stdout(std::io::stderr())
        .env("CC", &cc)
        .env("CXX", &cxx)
        .current_dir(dir)
        .status()
        .with_context(|| format!("running {}", kind.describe()))?;
    if !status.success() {
        bail!("{} failed", kind.describe());
    }
    Ok(())
}

/// `make`, or MinGW's `mingw32-make` on Windows.
fn make_tool(path: &OsString) -> Option<PathBuf> {
    ["make", "mingw32-make"]
        .iter()
        .find_map(|name| cxpm_fetch::tools::find_on_path(name, path))
}

/// Programs the build made under `dir`: executables git doesn't track (all
/// executables when it isn't a git checkout), without the nob program itself
/// and cxpm's own build folders. (name, absolute path), sorted by name.
pub fn programs(dir: &Path) -> Vec<(String, PathBuf)> {
    let tracked = tracked_files(dir);
    let mut found = Vec::new();
    walk(dir, dir, &tracked, &mut found);
    found.sort();
    found
}

fn tracked_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(out) = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(dir)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|s| dir.join(s))
        .collect()
}

fn walk(root: &Path, dir: &Path, tracked: &[PathBuf], found: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = path.strip_prefix(root).unwrap_or(&path);
        // file_type doesn't follow symlinks: linked folders aren't walked.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let cxpm_out = ["build/debug", "build/release"]
                .iter()
                .any(|d| rel == Path::new(d));
            if !name.starts_with('.') && !cxpm_out {
                walk(root, &path, tracked, found);
            }
        } else if dir == root && name.starts_with("nob") && !name.contains(".c") {
            // nob, nob.exe, nob.old: the build program.
        } else if !tracked.contains(&path) && is_program(&path) {
            let stem = name.strip_suffix(".exe").unwrap_or(&name).to_string();
            found.push((stem, path));
        }
    }
}

/// An executable program: `.exe` on Windows; elsewhere an executable ELF or
/// Mach-O file that isn't a shared library or object file.
fn is_program(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if cfg!(windows) {
        return name.to_ascii_lowercase().ends_with(".exe");
    }
    if name.contains(".so") || [".dylib", ".o", ".a"].iter().any(|e| name.ends_with(e)) {
        return false;
    }
    if !is_executable(path) {
        return false;
    }
    let mut magic = [0u8; 4];
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    if std::io::Read::read_exact(&mut f, &mut magic).is_err() {
        return false;
    }
    matches!(
        magic,
        [0x7f, b'E', b'L', b'F']
            | [0xcf, 0xfa, 0xed, 0xfe]
            | [0xce, 0xfa, 0xed, 0xfe]
            | [0xca, 0xfe, 0xba, 0xbe]
    )
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for f in files {
            let p = tmp.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "").unwrap();
        }
        tmp
    }

    #[test]
    fn detects_the_repos_own_build() {
        let d = |files: &[&str]| detect(tree(files).path());
        assert_eq!(d(&["nob.c", "main.c"]), Some(OwnBuild::Nob));
        assert_eq!(d(&["Makefile", "main.c"]), Some(OwnBuild::Make));
        assert_eq!(d(&["makefile"]), Some(OwnBuild::Make));
        // nob.c wins over a Makefile next to it.
        assert_eq!(d(&["Makefile", "nob.c"]), Some(OwnBuild::Nob));
        let script = if cfg!(windows) {
            None
        } else {
            Some(OwnBuild::Script)
        };
        assert_eq!(d(&["build.sh", "main.cpp"]), script);
        // CMake is cxpm's own path; configure generates the Makefile.
        assert_eq!(d(&["CMakeLists.txt", "Makefile"]), None);
        assert_eq!(d(&["configure", "Makefile"]), None);
        assert_eq!(d(&["main.cpp"]), None);
    }

    #[test]
    fn makefiles_that_start_the_program_are_left_out() {
        let runs = |text: &str| default_target_runs_program(text);
        // Seen in beginner repos: compile, then start the game.
        assert!(runs(
            "TARGET = pd\n\nall:\n\tg++ main.cpp -o $(TARGET)\n\t./$(TARGET)"
        ));
        assert!(runs("run: \n\tgcc ./src/*.c -o main\n\t@./main\n"));
        assert!(runs(
            "CC := gcc\n# build\nall: main\n\t$(CC) main.c\n\t.\\main.exe\n"
        ));
        // Only the first target counts; `run` further down is fine.
        assert!(!runs("all:\n\tcc main.c -o main\n\nrun: all\n\t./main\n"));
        assert!(!runs(
            "CFLAGS = -O2\nmain: main.c\n\tcc $(CFLAGS) main.c -o main\n"
        ));
        assert!(!runs(""));
        let tmp = tree(&["main.c"]);
        fs::write(
            tmp.path().join("Makefile"),
            "all:\n\tcc main.c -o main\n\t./main\n",
        )
        .unwrap();
        assert_eq!(detect(tmp.path()), None);
    }

    #[test]
    fn programs_skip_sources_and_cxpm_output() {
        let tmp = tree(&["main.c", "Makefile"]);
        let dir = tmp.path();
        let exe = |rel: &str| {
            let p = dir.join(format!("{rel}{}", env::consts::EXE_SUFFIX));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::copy(env::current_exe().unwrap(), &p).unwrap();
        };
        exe("out/game");
        exe("nob");
        exe("build/debug/guessed");
        exe(".hidden/tool");
        let names: Vec<String> = programs(dir).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["game"]);
    }
}
