//! `cxpm init` in a folder that already has code but no build file: find the
//! sources (`src/` or loose `.cpp` files), header folders and prebuilt
//! libraries (`libs/`), so `cxpm run` builds it the way `g++ *.cpp -Iinclude
//! -Llibs -l...` did.

use std::fs;
use std::path::Path;

const SOURCE_EXTENSIONS: &[&str] = &["cpp", "cc", "cxx", "c"];
const HEADER_EXTENSIONS: &[&str] = &["h", "hpp", "hh", "hxx", "inl", "ipp"];
/// Folders that hold other people's code (headers, prebuilt libraries).
const VENDOR_DIRS: &[&str] = &[
    "libs",
    "lib",
    "external",
    "extern",
    "third_party",
    "thirdparty",
    "3rdparty",
    "vendor",
    "deps",
    "dependencies",
];
/// Folders never searched for the project's own sources.
const SKIP_DIRS: &[&str] = &[
    "build", "target", "out", "bin", "obj", "tests", "test", "examples", "docs", "include", "inc",
];

/// Folders of a vendored library whose sources aren't part of the library
/// itself (Dear ImGui's `backends/` and `misc/` hold optional extras and
/// programs with their own `main`).
const VENDOR_SKIP_SOURCES: &[&str] = &[
    "samples",
    "example",
    "backends",
    "misc",
    "tools",
    "benchmark",
    "benchmarks",
    "cmake",
];
/// A library with one of these is a whole project with its own build:
/// its sources aren't compiled into the program.
const BUILD_FILES: &[&str] = &["CMakeLists.txt", "Makefile", "meson.build", "configure"];

/// Which prebuilt library files the compiler can link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toolchain {
    /// MinGW gcc: `.a`, `.dll.a`.
    Mingw,
    /// clang with Visual Studio's libraries: `.lib`.
    Msvc,
    Linux,
    Macos,
}

impl Toolchain {
    pub fn current(cxx: &str) -> Toolchain {
        if cfg!(windows) {
            if crate::project::targets_mingw(cxx) {
                Toolchain::Mingw
            } else {
                Toolchain::Msvc
            }
        } else if cfg!(target_os = "macos") {
            Toolchain::Macos
        } else {
            Toolchain::Linux
        }
    }

    /// Recipe platform names (`[version.<name>]`) for this toolchain.
    pub fn platforms(self) -> &'static [&'static str] {
        match self {
            Toolchain::Mingw => &["windows", "mingw"],
            Toolchain::Msvc => &["windows", "msvc"],
            Toolchain::Linux => &["linux"],
            Toolchain::Macos => &["macos"],
        }
    }

    fn links(self, file: &str) -> bool {
        let lower = file.to_ascii_lowercase();
        match self {
            Toolchain::Mingw => lower.ends_with(".a"),
            Toolchain::Msvc => lower.ends_with(".lib"),
            Toolchain::Linux => lower.ends_with(".a") || lower.ends_with(".so"),
            Toolchain::Macos => lower.ends_with(".a") || lower.ends_with(".dylib"),
        }
    }
}

/// What `cxpm init` found, as `[targets.<name>]` settings.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Existing {
    pub sources: Vec<String>,
    pub include: Vec<String>,
    pub link: Vec<String>,
    /// More than one file has a `main` (exercise folders, a program and its
    /// variants): one program per such file, each with the other sources.
    pub programs: Vec<Program>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub sources: Vec<String>,
}

impl Existing {
    /// The programs to build: (name, sources). One named `package`, or one
    /// per file with a `main`.
    pub fn targets(&self, package: &str) -> Vec<(String, Vec<String>)> {
        if self.programs.is_empty() {
            vec![(package.to_string(), self.sources.clone())]
        } else {
            self.programs
                .iter()
                .map(|p| (p.name.clone(), p.sources.clone()))
                .collect()
        }
    }
}

/// Whether `path` matches one of the source globs `detect` writes
/// (`*.cpp`, `src/**/*.cpp`, `libs/glad/src/*.c`). `path` is relative, `/`.
fn matches(path: &str, globs: &[String]) -> bool {
    globs.iter().any(|g| {
        let (dir, file) = g.rsplit_once('/').unwrap_or(("", g));
        let ext = file.trim_start_matches('*');
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(&ext.to_ascii_lowercase()) {
            return false;
        }
        let parent = path.rsplit_once('/').map_or("", |(d, _)| d);
        match dir.strip_suffix("/**") {
            Some(prefix) => path.starts_with(&format!("{prefix}/")),
            None => parent == dir,
        }
    })
}

/// Whether a source file defines `main` (`int main(`, `void main(`,
/// `int\nmain(`), ignoring comments.
fn has_main(path: &Path) -> bool {
    let Some(text) = read_code(path) else {
        return false;
    };
    let mut prev_line = String::new();
    for raw in text.lines() {
        let line = raw.split("//").next().unwrap_or("");
        let trimmed = line.trim_start();
        if trimmed.starts_with('*') || trimmed.starts_with("/*") {
            continue;
        }
        let mut at = 0;
        while let Some(i) = line[at..].find("main") {
            let pos = at + i;
            at = pos + 4;
            let before = line[..pos].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            if !line[pos + 4..].trim_start().starts_with('(') {
                continue;
            }
            let prefix = line[..pos].trim_end();
            let typed = ["int", "void", "auto"].iter().any(|t| prefix.ends_with(t));
            if typed || (prefix.is_empty() && prev_line.trim_end().ends_with("int")) {
                return true;
            }
        }
        if !trimmed.is_empty() {
            prev_line = line.to_string();
        }
    }
    false
}

/// Every file under `dir` (relative, `/`), skipping hidden and build folders.
fn all_files(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for p in entries(dir) {
        let name = name_of(&p);
        let lower = name.to_ascii_lowercase();
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if p.is_dir() {
            if !hidden(&name) && !["build", "out", "target", "bin", "obj"].contains(&lower.as_str())
            {
                all_files(&p, &path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// One program per file with a `main`, when there are several, or when a
/// build program (`nob.c`) sits next to them: it is the repo's build tool,
/// never part of a program, so the sources are listed without it.
fn programs(dir: &Path, sources: &[String]) -> Vec<Program> {
    let mut files = Vec::new();
    all_files(dir, "", &mut files);
    files.retain(|f| matches(f, sources));
    let build_tool = files.iter().any(|f| f == "nob.c");
    files.retain(|f| f != "nob.c");
    let vendored = |f: &str| {
        let first = f.split('/').next().unwrap_or("").to_ascii_lowercase();
        VENDOR_DIRS.contains(&first.as_str())
    };
    let mains: Vec<&String> = files
        .iter()
        .filter(|f| !vendored(f) && has_main(&dir.join(f)))
        .collect();
    if mains.is_empty() || (mains.len() < 2 && !build_tool) {
        return Vec::new();
    }
    let others: Vec<String> = files
        .iter()
        .filter(|f| !mains.contains(f))
        .cloned()
        .collect();
    let mut out: Vec<Program> = Vec::new();
    for main in mains {
        let stem = Path::new(main.as_str())
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .replace('.', "-");
        let mut name = package_name(Path::new(&stem));
        if out.iter().any(|p| p.name == name) {
            name = package_name(Path::new(&main.replace(['/', '.'], "-")));
        }
        let mut sources = vec![main.clone()];
        sources.extend(others.iter().cloned());
        out.push(Program { name, sources });
    }
    out
}

fn ext_in(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .is_some_and(|e| list.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()))
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn entries(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut list: Vec<_> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    list.sort();
    list
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Source extensions used anywhere under `dir` (recursively, skipping hidden
/// folders).
fn source_exts_under(dir: &Path, found: &mut Vec<String>) {
    for p in entries(dir) {
        if p.is_dir() {
            if !hidden(&name_of(&p)) {
                source_exts_under(&p, found);
            }
        } else if ext_in(&p, SOURCE_EXTENSIONS) {
            let ext = p
                .extension()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            if !found.contains(&ext) {
                found.push(ext);
            }
        }
    }
}

fn globs(prefix: &str, exts: &[String]) -> Vec<String> {
    exts.iter().map(|e| format!("{prefix}*.{e}")).collect()
}

/// Look at `dir`. `None` when there's no code to build (a new project).
pub fn detect(dir: &Path, toolchain: Toolchain) -> Option<Existing> {
    let mut found = Existing::default();
    let top = entries(dir);
    let is_source = |p: &&std::path::PathBuf| p.is_file() && ext_in(p, SOURCE_EXTENSIONS);

    // Sources: src/ if it has any, else the loose files at the top, plus
    // other folders of the project's own code.
    let mut src_exts = Vec::new();
    if dir.join("src").is_dir() {
        source_exts_under(&dir.join("src"), &mut src_exts);
    }
    if !src_exts.is_empty() {
        found.sources = globs("src/**/", &src_exts);
    } else {
        let mut root_exts: Vec<String> = Vec::new();
        for p in top.iter().filter(is_source) {
            let e = p
                .extension()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            if !root_exts.contains(&e) {
                root_exts.push(e);
            }
        }
        found.sources = globs("", &root_exts);
        for sub in top.iter().filter(|p| p.is_dir()) {
            let name = name_of(sub);
            let lower = name.to_ascii_lowercase();
            if hidden(&name)
                || SKIP_DIRS.contains(&lower.as_str())
                || VENDOR_DIRS.contains(&lower.as_str())
                || lower.starts_with("cmake-build")
            {
                continue;
            }
            let mut exts = Vec::new();
            source_exts_under(sub, &mut exts);
            found.sources.extend(globs(&format!("{name}/**/"), &exts));
        }
    }
    if found.sources.is_empty() {
        return None;
    }

    // Header folders: include/ (or inc/), headers loose at the top.
    for name in ["include", "inc", "headers"] {
        if dir.join(name).is_dir() {
            found.include.push(name.to_string());
        }
    }
    if top
        .iter()
        .any(|p| p.is_file() && ext_in(p, HEADER_EXTENSIONS))
        && !found.sources[0].starts_with('*')
    {
        found.include.push(".".to_string());
    }

    // Other people's code: their include/ folders (or headers loose in the
    // vendor folder), sources shipped to be compiled along (Dear ImGui,
    // glad), and the library files this compiler can link.
    let mut libs = Vec::new();
    let mut vendored = Vec::new();
    for vendor in top
        .iter()
        .filter(|p| p.is_dir() && VENDOR_DIRS.contains(&name_of(p).to_ascii_lowercase().as_str()))
    {
        let mut scan = VendorScan {
            root: dir,
            toolchain,
            include: &mut found.include,
            libs: &mut libs,
            sources: &mut vendored,
        };
        scan.dir(vendor, 0, true);
    }
    found.sources.extend(vendored);
    found.link = pick_libraries(libs);
    found.programs = programs(dir, &found.sources);
    Some(found)
}

/// `#include`s in the project's own files (not vendor folders, tests or
/// build output) that aren't headers the project has: the libraries it
/// expects to be installed (`raylib.h`, `fmt/core.h`).
pub fn external_includes(dir: &Path, found: &Existing) -> Vec<String> {
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    let search: Vec<std::path::PathBuf> = std::iter::once(dir.to_path_buf())
        .chain(found.include.iter().map(|i| dir.join(i)))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for file in files {
        let Some(text) = read_code(&file) else {
            continue;
        };
        for include in text.lines().filter_map(include_of) {
            let local = file
                .parent()
                .into_iter()
                .chain(search.iter().map(|p| p.as_path()))
                .any(|d| d.join(&include).exists());
            if !local && !out.contains(&include) {
                out.push(include);
            }
        }
    }
    out
}

/// Drops vendor include folders (`external/include`) that only hold copies
/// of registry libraries' headers, when no library file came along that this
/// compiler can link (a Windows SDL download, built on Linux): the registry's
/// library is used instead. With linkable files, the repo's headers and
/// libraries stay together.
pub fn drop_headers_without_libraries(
    dir: &Path,
    found: &mut Existing,
    known: impl Fn(&str) -> bool,
) {
    if !found.link.is_empty() {
        return;
    }
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    let includes: Vec<String> = files
        .iter()
        .filter_map(|f| read_code(f))
        .flat_map(|text| text.lines().filter_map(include_of).collect::<Vec<_>>())
        .collect();
    found.include.retain(|folder| {
        let first = folder.split('/').next().unwrap_or("").to_ascii_lowercase();
        if !VENDOR_DIRS.contains(&first.as_str()) {
            return true;
        }
        let here: Vec<&String> = includes
            .iter()
            .filter(|i| dir.join(folder).join(i).is_file())
            .collect();
        here.is_empty() || !here.iter().all(|i| known(i))
    });
}

/// Folders an `#include "dir/file.h"` in the project's code needs on the
/// include path, found where that path exists in the repo (`src/` for
/// `menus/MainMenu.h`, `Libraries/include` for `glad/glad.h`). Includes the
/// registry has a library for (`known`) stay with the registry: a repo's copy
/// of GLFW's headers often comes without a library this compiler can link.
pub fn add_include_roots(dir: &Path, found: &mut Existing, known: impl Fn(&str) -> bool) {
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    let mut all = Vec::new();
    all_files(dir, "", &mut all);
    for file in files {
        let Some(text) = read_code(&file) else {
            continue;
        };
        for include in text.lines().filter_map(include_of) {
            if !include.contains('/') || include.starts_with('.') || known(&include) {
                continue;
            }
            let local = file
                .parent()
                .into_iter()
                .map(Path::to_path_buf)
                .chain(std::iter::once(dir.to_path_buf()))
                .chain(found.include.iter().map(|i| dir.join(i)))
                .any(|d| d.join(&include).is_file());
            if local {
                continue;
            }
            let suffix = format!("/{include}");
            let root = all
                .iter()
                .filter_map(|f| f.strip_suffix(&suffix))
                .min_by_key(|r| (r.matches('/').count(), r.len()));
            if let Some(root) = root
                && !found.include.iter().any(|i| i == root)
            {
                found.include.push(root.to_string());
            }
        }
    }
}

/// A source file's text, also when it isn't UTF-8 (code saved by Visual
/// Studio in a Windows code page): `#include` lines are ASCII either way.
fn read_code(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The path in `#include <x>` / `#include "x"`.
fn include_of(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = rest.strip_prefix("include")?.trim_start();
    let (open, close) = match rest.chars().next()? {
        '<' => ('<', '>'),
        '"' => ('"', '"'),
        _ => return None,
    };
    let inner = rest.strip_prefix(open)?;
    Some(inner[..inner.find(close)?].trim().to_string())
}

/// The project's own source and header files.
fn collect_code(dir: &Path, top: bool, out: &mut Vec<std::path::PathBuf>) {
    for p in entries(dir) {
        let name = name_of(&p);
        let lower = name.to_ascii_lowercase();
        if p.is_dir() {
            let skip = hidden(&name)
                || VENDOR_DIRS.contains(&lower.as_str())
                || lower.starts_with("cmake-build")
                || (top
                    && SKIP_DIRS.contains(&lower.as_str())
                    && lower != "include"
                    && lower != "inc");
            if !skip {
                collect_code(&p, false, out);
            }
        } else if ext_in(&p, SOURCE_EXTENSIONS) || ext_in(&p, HEADER_EXTENSIONS) {
            out.push(p);
        }
    }
}

/// Packages a CMake project asks for: `find_package(<Name> ...)` in its
/// CMakeLists.txt files (not build output or vendored code). `QUIET` ones
/// without `REQUIRED` are optional and left out.
/// With the version asked for, if any (`find_package(SFML 2.6 ...)`).
pub fn cmake_find_packages(dir: &Path) -> Vec<(String, Option<String>)> {
    let mut files = Vec::new();
    cmake_files(dir, &mut files);
    let mut names: Vec<(String, Option<String>)> = Vec::new();
    for file in files {
        let Some(text) = read_code(&file) else {
            continue;
        };
        let code: String = text
            .lines()
            .map(|l| l.split('#').next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        let lower = code.to_ascii_lowercase();
        let mut at = 0;
        while let Some(i) = lower[at..].find("find_package") {
            let start = at + i + "find_package".len();
            at = start;
            let before = lower[..start - "find_package".len()].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue; // pkg_find_package, my_find_package
            }
            let rest = code[start..].trim_start();
            let Some(args) = rest.strip_prefix('(') else {
                continue;
            };
            let Some(end) = args.find(')') else { continue };
            let words: Vec<&str> = args[..end].split_whitespace().collect();
            let Some(name) = words.first() else { continue };
            let optional = words.contains(&"QUIET") && !words.contains(&"REQUIRED");
            let version = words
                .get(1)
                .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
                .map(|v| v.to_string());
            if !optional && !name.contains('$') && !names.iter().any(|(n, _)| n == name) {
                names.push((name.to_string(), version));
            }
        }
    }
    names
}

fn cmake_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for p in entries(dir) {
        let name = name_of(&p);
        let lower = name.to_ascii_lowercase();
        if p.is_dir() {
            let skip = hidden(&name)
                || VENDOR_DIRS.contains(&lower.as_str())
                || ["build", "out", "target"].contains(&lower.as_str())
                || lower.starts_with("cmake-build");
            if !skip {
                cmake_files(&p, out);
            }
        } else if name == "CMakeLists.txt" {
            out.push(p);
        }
    }
}

/// CMake packages that come with CMake or the system, not from a registry.
const SYSTEM_CMAKE_PACKAGES: &[&str] = &[
    "Threads",
    "OpenGL",
    "PkgConfig",
    "X11",
    "Vulkan",
    "OpenMP",
    "Git",
    "Doxygen",
    "Python",
    "Python3",
    "PythonInterp",
    "PythonLibs",
    "Perl",
    "BISON",
    "FLEX",
    "Iconv",
    "Intl",
    "Java",
    "JNI",
    "CUDA",
    "CUDAToolkit",
    "Wayland",
    "Curses",
];

/// Registry libraries for `find_package` names, and the names that need
/// installing some other way (Boost, Qt...).
pub fn cmake_libraries(
    registry: &cxpm_registry::Registry,
    names: &[(String, Option<String>)],
) -> (Vec<(String, String)>, Vec<String>) {
    let mut libs: Vec<(String, String)> = Vec::new();
    let mut missing = Vec::new();
    for (name, wanted) in names {
        let found = registry.package_for_cmake(name).and_then(|p| {
            let package = registry.get(p)?;
            let version = match wanted {
                Some(w) => package.latest_matching(w)?,
                None => package.latest()?,
            };
            Some((p, version))
        });
        match found {
            Some((p, v)) => {
                if !libs.iter().any(|(n, _)| n == p) {
                    libs.push((p.to_string(), v.to_string()));
                }
            }
            None if !SYSTEM_CMAKE_PACKAGES.contains(&name.as_str()) => missing.push(name.clone()),
            None => {}
        }
    }
    (libs, missing)
}

/// A build system cxpm doesn't use, if the folder has one: (what, how to
/// build with it).
pub fn other_build_system(dir: &Path) -> Option<(&'static str, &'static str)> {
    let has = |f: &str| dir.join(f).is_file();
    let has_ext = |ext: &str| {
        entries(dir)
            .iter()
            .any(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
    };
    if has("nob.c") {
        Some(("its own build program (nob.c)", "cc -o nob nob.c && ./nob"))
    } else if has("meson.build") {
        Some((
            "Meson (meson.build)",
            "meson setup build && meson compile -C build",
        ))
    } else if has("configure") || has("configure.ac") {
        Some(("autotools (configure)", "./configure && make"))
    } else if has("BUILD.bazel") || has("WORKSPACE") || has("MODULE.bazel") {
        Some(("Bazel", "bazel build //..."))
    } else if has("Makefile") || has("makefile") || has("GNUmakefile") {
        Some(("a Makefile", "make"))
    } else if has_ext("sln") || has_ext("vcxproj") {
        Some(("Visual Studio (.sln)", "open it in Visual Studio"))
    } else if has("premake5.lua") {
        Some(("premake (premake5.lua)", "premake5 gmake2 && make"))
    } else {
        None
    }
}

/// Headers of Linux and macOS that Windows (MinGW included) doesn't have.
const POSIX_ONLY: &[&str] = &[
    "termios.h",
    "poll.h",
    "dlfcn.h",
    "sys/socket.h",
    "sys/ioctl.h",
    "sys/mman.h",
    "sys/wait.h",
    "sys/select.h",
    "sys/epoll.h",
    "sys/un.h",
    "arpa/inet.h",
    "netinet/in.h",
    "netdb.h",
    "pwd.h",
    "grp.h",
];

/// OpenGL headers that come from Linux's own packages, not the registry:
/// (header, apt, dnf, pacman package).
const LINUX_SYSTEM_HEADERS: &[(&str, &str, &str, &str)] = &[
    ("GL/gl.h", "libgl-dev", "mesa-libGL-devel", "mesa"),
    ("GL/glew.h", "libglew-dev", "glew-devel", "glew"),
];

/// The hint for Linux system headers the code includes that aren't
/// installed, with the command for this system's package manager.
fn system_header_hint(missing: &[&str], manager: Option<crate::doctor::Manager>) -> Option<String> {
    use crate::doctor::Manager;
    let rows: Vec<_> = LINUX_SYSTEM_HEADERS
        .iter()
        .filter(|(h, ..)| missing.contains(h))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut packages: Vec<&str> = Vec::new();
    for (_, apt, dnf, pacman) in &rows {
        let p = match manager {
            Some(Manager::Dnf) => *dnf,
            Some(Manager::Pacman) => *pacman,
            _ => *apt,
        };
        if !packages.contains(&p) {
            packages.push(p);
        }
    }
    let list = packages.join(" ");
    let install = match manager {
        Some(Manager::Apt) => format!("sudo apt install {list}"),
        Some(Manager::Dnf) => format!("sudo dnf install {list}"),
        Some(Manager::Pacman) => format!("sudo pacman -S --needed {list}"),
        _ => format!("install {list} (Debian/Ubuntu names) with your package manager"),
    };
    let headers: Vec<&str> = rows.iter().map(|(h, ..)| *h).collect();
    let which = if headers.len() == 1 {
        "which comes"
    } else {
        "which come"
    };
    Some(format!(
        "this code uses {}, {which} from your system, not a library cxpm downloads: {install}",
        headers.join(", ")
    ))
}

/// After a failed build: likely causes found in the project's `#include`s,
/// as sentences. `windows`: the build ran on Windows.
pub fn failure_hints(dir: &Path, windows: bool) -> Vec<String> {
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    let mut hints: Vec<String> = Vec::new();
    let mut posix: Vec<String> = Vec::new();
    let mut system: Vec<&str> = Vec::new();
    for file in &files {
        let Some(text) = read_code(file) else {
            continue;
        };
        let rel_file = relative(dir, file);
        let bases: Vec<std::path::PathBuf> = file
            .parent()
            .into_iter()
            .map(Path::to_path_buf)
            .chain(["", "include", "inc", "src"].iter().map(|d| dir.join(d)))
            .collect();
        // How deep in #if blocks each line is: POSIX headers inside one
        // (`#ifndef _WIN32`) are for other systems on purpose.
        let mut depth = 0usize;
        for line in text.lines() {
            let directive = line.trim_start().strip_prefix('#').map(str::trim_start);
            match directive {
                Some(d) if d.starts_with("if") => depth += 1,
                Some(d) if d.starts_with("endif") => depth = depth.saturating_sub(1),
                _ => {}
            }
            let Some(include) = include_of(line) else {
                continue;
            };
            if windows
                && depth == 0
                && POSIX_ONLY.contains(&include.as_str())
                && !posix.contains(&include)
            {
                posix.push(include.clone());
            }
            if bases.iter().any(|b| b.join(&include).exists()) {
                continue;
            }
            if cfg!(target_os = "linux")
                && !windows
                && let Some((h, ..)) = LINUX_SYSTEM_HEADERS.iter().find(|(h, ..)| *h == include)
                && !["/usr/include", "/usr/local/include"]
                    .iter()
                    .any(|d| Path::new(d).join(h).exists())
                && !system.contains(h)
            {
                system.push(h);
            }
            if let Some(actual) = bases
                .iter()
                .find_map(|b| resolve_ignoring_case(b, &include))
            {
                let hint = format!(
                    "{rel_file} includes \"{include}\", but the file is {} \
                     (Linux tells upper and lower case apart): fix the #include",
                    relative(dir, &actual)
                );
                if !hints.contains(&hint) {
                    hints.push(hint);
                }
            }
        }
    }
    if !posix.is_empty() {
        hints.push(format!(
            "this code uses {}, which Windows doesn't have: it's written for Linux or \
             macOS. On Windows, build it in WSL",
            posix.join(", ")
        ));
    }
    if !system.is_empty() {
        let os_release = fs::read_to_string("/etc/os-release").ok();
        let manager = crate::doctor::Manager::detect(std::env::consts::OS, os_release.as_deref());
        hints.extend(system_header_hint(&system, manager));
    }
    hints
}

/// The project's own source and header files, for [`missing_libraries`].
pub fn code_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    files
}

/// After a failed build: registry libraries that `files` `#include` but the
/// project doesn't have (`have`), as (file, include, library), one per
/// library. Headers found next to the code, under `dir` (its `include/`,
/// `inc/`, `src/`), or by the compiler (`compiler_finds`) don't count.
pub fn missing_libraries(
    dir: &Path,
    files: &[std::path::PathBuf],
    registry: &cxpm_registry::Registry,
    have: &[&str],
    compiler_finds: impl Fn(&str) -> bool,
) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for file in files {
        let Some(text) = read_code(file) else {
            continue;
        };
        let bases: Vec<std::path::PathBuf> = file
            .parent()
            .into_iter()
            .map(Path::to_path_buf)
            .chain(["", "include", "inc", "src"].iter().map(|d| dir.join(d)))
            .collect();
        for include in text.lines().filter_map(include_of) {
            let Some(name) = registry.package_for_include(&include) else {
                continue;
            };
            if have.contains(&name)
                || out.iter().any(|(_, _, n)| n == name)
                || bases.iter().any(|b| b.join(&include).exists())
                || compiler_finds(&include)
            {
                continue;
            }
            let shown = if file.starts_with(dir) {
                relative(dir, file)
            } else {
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            out.push((shown, include, name.to_string()));
        }
    }
    out
}

/// `rel` under `base`, matching each part without regard to case.
fn resolve_ignoring_case(base: &Path, rel: &str) -> Option<std::path::PathBuf> {
    let mut at = base.to_path_buf();
    for part in rel.split('/') {
        if part == "." || part.is_empty() {
            continue;
        }
        if part == ".." {
            at = at.parent()?.to_path_buf();
            continue;
        }
        let exact = at.join(part);
        at = if exact.exists() {
            exact
        } else {
            fs::read_dir(&at)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| name_of(p).eq_ignore_ascii_case(part))?
        };
    }
    Some(at)
}

/// Headers the system often has already (GLU, GLUT): its copy is used when
/// the compiler finds one, and otherwise the registry's library, so there's
/// nothing to install either way. A cxpm.toml that names the registry
/// library always gets that one.
const SYSTEM_FIRST: &[&str] = &["GL/glu.h", "GL/glut.h", "GL/freeglut.h"];

/// `includes` split in two: those to look up in the registry, and those to
/// look up as system libraries. A [`SYSTEM_FIRST`] header goes to one side,
/// depending on `on_system`; every other include goes to both.
pub fn split_system_first(
    includes: &[String],
    on_system: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (mut registry, mut system) = (Vec::new(), Vec::new());
    // These headers include GL/glu.h themselves.
    let needs_glu = ["GL/glew.h", "GL/glut.h", "GL/freeglut.h"];
    let glu = String::from("GL/glu.h");
    let implied = (includes.iter().any(|i| needs_glu.contains(&i.as_str()))
        && !includes.contains(&glu))
    .then_some(&glu);
    for include in includes.iter().chain(implied) {
        if !SYSTEM_FIRST.contains(&include.as_str()) {
            registry.push(include.clone());
            system.push(include.clone());
        } else if on_system(include) {
            system.push(include.clone());
        } else {
            registry.push(include.clone());
        }
    }
    (registry, system)
}

/// Whether a [`SYSTEM_FIRST`] header is left to the system: the compiler
/// finds it, or the registry's library for it doesn't build here (GLU on
/// macOS, which has its own as `OpenGL/glu.h`).
pub fn system_has(
    registry: &cxpm_registry::Registry,
    cxx: &str,
    toolchain: Toolchain,
    header: &str,
) -> bool {
    let unsupported = registry
        .package_for_include(header)
        .and_then(|name| registry.get(name))
        .and_then(|p| p.release(&p.latest()?))
        .is_some_and(|r| r.unsupported_on(toolchain.platforms()).is_some());
    unsupported || compiler_finds(cxx, header)
}

/// Whether the compiler finds `<header>` without help (the system's GLU).
pub fn compiler_finds(cxx: &str, header: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new(cxx)
        .args(["-x", "c++", "-E", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "#include <{header}>");
    }
    child.wait().is_ok_and(|s| s.success())
}

/// Registry libraries (name, newest version) behind `includes`.
pub fn libraries(registry: &cxpm_registry::Registry, includes: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for include in includes {
        let Some(name) = registry.package_for_include(include) else {
            continue;
        };
        let Some(version) = registry.get(name).and_then(|p| p.latest()) else {
            continue;
        };
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), version.to_string()));
        }
    }
    out
}

/// Libraries whose code changed so much between major versions that the
/// code shows which one it was written for: (library, version wanted, a
/// line that only code for that version has).
type ApiHint = (&'static str, &'static str, fn(&str) -> bool);
const OLDER_API: &[ApiHint] = &[
    // SFML 2: `window.pollEvent(event)`; SFML 3's takes no argument.
    ("sfml", "2", |line| {
        line.split("pollEvent(")
            .nth(1)
            .is_some_and(|rest| !rest.trim_start().starts_with(')'))
    }),
];

/// Switch libraries picked from `#include`s to the older version the code
/// was written for (SFML 2 code gets SFML 2.6, not 3).
pub fn older_versions_for_code(
    dir: &Path,
    registry: &cxpm_registry::Registry,
    libs: &mut [(String, String)],
) {
    let mut files = Vec::new();
    collect_code(dir, true, &mut files);
    let texts: Vec<String> = files.iter().filter_map(|f| read_code(f)).collect();
    for (lib, version) in libs.iter_mut() {
        for (name, wanted, uses) in OLDER_API {
            if lib == name
                && texts.iter().any(|t| t.lines().any(uses))
                && let Some(v) = registry.get(name).and_then(|p| p.latest_matching(wanted))
            {
                *version = v.to_string();
            }
        }
    }
}

/// A package name from a folder name (`Stack Display` -> `Stack-Display`).
pub fn package_name(dir: &Path) -> String {
    let raw = name_of(dir);
    let name: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-').to_string();
    if name.is_empty() {
        "app".to_string()
    } else {
        name
    }
}

/// The manifest for a folder without cxpm.toml, what was found, and the
/// libraries (name, version) its includes name.
pub type Implicit = (cxpm_manifest::Manifest, Existing, Vec<(String, String)>);

/// What a folder without cxpm.toml builds as: its code as `detect` finds it,
/// plus the registry libraries its includes name. `None` without code.
pub fn implicit_manifest(
    dir: &Path,
    cxx: &str,
    toolchain: Toolchain,
    registry: impl FnOnce() -> anyhow::Result<cxpm_registry::Registry>,
) -> anyhow::Result<Option<Implicit>> {
    use cxpm_manifest::{Dependency, DependencySource, Manifest, Target, TargetKind};
    let Some(mut found) = detect(dir, toolchain) else {
        return Ok(None);
    };
    let registry = registry()?;
    drop_headers_without_libraries(dir, &mut found, |i| {
        registry.package_for_include(i).is_some()
    });
    // Libraries first: the folders added next may hold copies of their headers.
    let all = external_includes(dir, &found);
    let (includes, system_includes) =
        split_system_first(&all, |h| system_has(&registry, cxx, toolchain, h));
    let mut libs = libraries(&registry, &includes);
    older_versions_for_code(dir, &registry, &mut libs);
    add_include_roots(dir, &mut found, |i| {
        registry.package_for_include(i).is_some()
    });
    let system = match toolchain {
        Toolchain::Mingw | Toolchain::Msvc => crate::links::windows_libs_for(&includes),
        Toolchain::Linux => crate::links::linux_libs_for(&system_includes),
        Toolchain::Macos => Vec::new(),
    };
    for lib in system {
        if !found.link.contains(&lib) {
            found.link.push(lib);
        }
    }
    let name = package_name(dir);
    let mut manifest = Manifest::new_bin(&name)?;
    for (target, sources) in found.targets(&name) {
        manifest.targets.insert(
            target,
            Target {
                kind: TargetKind::Bin,
                sources,
                include: found.include.clone(),
                link: found.link.clone(),
            },
        );
    }
    for (lib, version) in &libs {
        manifest.dependencies.insert(
            lib.clone(),
            Dependency {
                source: DependencySource::Registry {
                    version: version.clone(),
                },
                cmake_args: Vec::new(),
            },
        );
    }
    Ok(Some((manifest, found, libs)))
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

struct VendorScan<'a> {
    root: &'a Path,
    toolchain: Toolchain,
    include: &'a mut Vec<String>,
    libs: &'a mut Vec<String>,
    sources: &'a mut Vec<String>,
}

impl VendorScan<'_> {
    /// `compile`: sources found here are compiled with the program (false
    /// inside a library that has its own build file, or its extras).
    fn dir(&mut self, dir: &Path, depth: usize, compile: bool) {
        let items = entries(dir);
        let name = name_of(dir).to_ascii_lowercase();
        if name == "include" {
            self.include.push(relative(self.root, dir));
            return;
        }
        let compile = compile
            && !SKIP_DIRS.contains(&name.as_str())
            && !VENDOR_SKIP_SOURCES.contains(&name.as_str())
            && !BUILD_FILES.iter().any(|f| dir.join(f).is_file());
        if items
            .iter()
            .any(|p| p.is_file() && ext_in(p, HEADER_EXTENSIONS))
        {
            self.include.push(relative(self.root, dir));
        }
        if compile {
            let mut exts: Vec<String> = Vec::new();
            for p in items.iter().filter(|p| p.is_file()) {
                if ext_in(p, SOURCE_EXTENSIONS) {
                    let e = p
                        .extension()
                        .unwrap()
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    if !exts.contains(&e) {
                        exts.push(e);
                    }
                }
            }
            let prefix = format!("{}/", relative(self.root, dir));
            self.sources.extend(globs(&prefix, &exts));
        }
        for p in &items {
            if p.is_file() && self.toolchain.links(&name_of(p)) {
                self.libs.push(relative(self.root, p));
            } else if p.is_dir() && depth < 4 && !hidden(&name_of(p)) {
                self.dir(p, depth + 1, compile);
            }
        }
    }
}

/// Drop library files that duplicate another: debug builds (`foo-d.lib`,
/// `food.lib` is too ambiguous to guess) and, of `libfoo.a` + `libfoo.dll.a`,
/// the import library (static wins).
fn pick_libraries(files: Vec<String>) -> Vec<String> {
    let stem = |f: &str| -> String {
        let lower = f.to_ascii_lowercase();
        for ext in [".dll.a", ".a", ".lib", ".so", ".dylib"] {
            if let Some(s) = lower.strip_suffix(ext) {
                return s.to_string();
            }
        }
        lower
    };
    files
        .iter()
        .filter(|f| {
            let s = stem(f);
            let is_debug = s
                .strip_suffix("-d")
                .is_some_and(|base| files.iter().any(|o| stem(o) == base));
            let shadowed_import = f.to_ascii_lowercase().ends_with(".dll.a")
                && files
                    .iter()
                    .any(|o| !o.to_ascii_lowercase().ends_with(".dll.a") && stem(o) == s);
            !is_debug && !shadowed_import
        })
        .cloned()
        .collect()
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
    fn loose_files_like_g_plus_plus_star() {
        let t = tree(&["main.cpp", "player.cpp", "player.h", "notes.txt"]);
        let e = detect(t.path(), Toolchain::Mingw).unwrap();
        assert_eq!(e.sources, ["*.cpp"]);
        assert!(
            e.include.is_empty(),
            "headers next to the sources need nothing"
        );
        assert!(e.link.is_empty());
    }

    #[test]
    fn src_include_and_libs() {
        let t = tree(&[
            "src/main.cpp",
            "src/game/world.cpp",
            "src/util.c",
            "include/game/world.h",
            "libs/glfw/include/GLFW/glfw3.h",
            "libs/glfw/lib-mingw-w64/libglfw3.a",
            "libs/glfw/lib-mingw-w64/libglfw3dll.a",
            "libs/glfw/lib-vc2022/glfw3.lib",
            "libs/stb/stb_image.h",
            "tests/test_world.cpp",
            "build/debug/obj/x.cpp",
        ]);
        let e = detect(t.path(), Toolchain::Mingw).unwrap();
        assert_eq!(e.sources, ["src/**/*.cpp", "src/**/*.c"]);
        assert_eq!(e.include, ["include", "libs/glfw/include", "libs/stb"]);
        assert_eq!(
            e.link,
            [
                "libs/glfw/lib-mingw-w64/libglfw3.a",
                "libs/glfw/lib-mingw-w64/libglfw3dll.a"
            ]
        );
        let msvc = detect(t.path(), Toolchain::Msvc).unwrap();
        assert_eq!(msvc.link, ["libs/glfw/lib-vc2022/glfw3.lib"]);
    }

    #[test]
    fn vendored_sources_are_compiled_with_the_program() {
        let t = tree(&[
            "main.cpp",
            "libs/imgui/imgui.cpp",
            "libs/imgui/imgui_draw.cpp",
            "libs/imgui/imgui.h",
            "libs/imgui/backends/imgui_impl_dx12.cpp",
            "libs/imgui/examples/example_glfw/main.cpp",
            "libs/imgui/misc/fonts/binary_to_compressed_c.cpp",
            "libs/glad/include/glad/glad.h",
            "libs/glad/src/glad.c",
            // A whole project with its own build: not compiled along.
            "libs/glfw/CMakeLists.txt",
            "libs/glfw/src/window.c",
            "libs/glfw/include/GLFW/glfw3.h",
            "libs/glfw/tests/events.c",
        ]);
        let e = detect(t.path(), Toolchain::Mingw).unwrap();
        assert_eq!(
            e.sources,
            ["*.cpp", "libs/glad/src/*.c", "libs/imgui/*.cpp"]
        );
        assert_eq!(
            e.include,
            ["libs/glad/include", "libs/glfw/include", "libs/imgui"]
        );
    }

    #[test]
    fn copied_headers_without_a_library_give_way_to_the_registry() {
        // SDL's Windows download in a repo, built where its files don't link.
        let t = tree(&[
            "main.cpp",
            "external/include/SDL.h",
            "external/lib/x64/SDL2.lib",
        ]);
        fs::write(t.path().join("main.cpp"), "#include \"SDL.h\"\n").unwrap();
        let mut e = detect(t.path(), Toolchain::Linux).unwrap();
        assert_eq!(e.include, ["external/include"]);
        assert!(external_includes(t.path(), &e).is_empty());
        drop_headers_without_libraries(t.path(), &mut e, |i| i == "SDL.h");
        assert!(e.include.is_empty());
        assert_eq!(external_includes(t.path(), &e), ["SDL.h"]);

        // A header the registry doesn't know keeps its folder.
        let mut e = detect(t.path(), Toolchain::Linux).unwrap();
        drop_headers_without_libraries(t.path(), &mut e, |_| false);
        assert_eq!(e.include, ["external/include"]);

        // With a library this compiler links, the repo's copy is used.
        let mut e = detect(t.path(), Toolchain::Msvc).unwrap();
        assert!(!e.link.is_empty(), "{e:?}");
        drop_headers_without_libraries(t.path(), &mut e, |i| i == "SDL.h");
        assert_eq!(e.include, ["external/include"]);
    }

    #[test]
    fn include_paths_are_found_where_the_headers_are() {
        let t = tree(&[
            "src/main.cpp",
            "src/core/state.cpp",
            "src/menus/menu.h",
            "Libraries/include/glad/glad.h",
            "Libraries/include/GLFW/glfw3.h",
            "glad.c",
        ]);
        fs::write(
            t.path().join("src/core/state.cpp"),
            "#include \"menus/menu.h\"\n#include <glad/glad.h>\n#include <GLFW/glfw3.h>\n\
             #include \"nowhere/x.h\"\n#include <vector>\n",
        )
        .unwrap();
        let mut e = detect(t.path(), Toolchain::Mingw).unwrap();
        // Libraries are taken from the includes before: GLFW stays with the
        // registry (the repo has its headers, not a library to link).
        let before = external_includes(t.path(), &e);
        assert_eq!(
            before,
            [
                "menus/menu.h",
                "glad/glad.h",
                "GLFW/glfw3.h",
                "nowhere/x.h",
                "vector"
            ]
        );
        add_include_roots(t.path(), &mut e, |i| i.starts_with("GLFW/"));
        assert_eq!(e.include, ["src", "Libraries/include"]);
        assert_eq!(external_includes(t.path(), &e), ["nowhere/x.h", "vector"]);
    }

    #[test]
    fn static_beats_import_and_release_beats_debug() {
        let t = tree(&[
            "main.cpp",
            "lib/libSDL2.a",
            "lib/libSDL2.dll.a",
            "lib/libfoo.dll.a",
            "lib/sfml-graphics.lib",
            "lib/sfml-graphics-d.lib",
        ]);
        let e = detect(t.path(), Toolchain::Mingw).unwrap();
        assert_eq!(e.link, ["lib/libSDL2.a", "lib/libfoo.dll.a"]);
        let e = detect(t.path(), Toolchain::Msvc).unwrap();
        assert_eq!(e.link, ["lib/sfml-graphics.lib"]);
    }

    #[test]
    fn includes_of_libraries_the_code_expects() {
        let t = tree(&[]);
        let w = |f: &str, text: &str| {
            let p = t.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        w(
            "main.cpp",
            "#include <iostream>\n#include \"raylib.h\"\n  #  include <fmt/core.h> // x\n\
             #include \"Stack.hpp\"\n#include \"Fonts/a_font.h\"\n#include \"game.h\"\n",
        );
        w(
            "Stack.hpp",
            "#pragma once\n#include <vector>\n#include \"raylib.h\"\n",
        );
        w("Fonts/a_font.h", "unsigned char a[] = {0};\n");
        w("include/game.h", "#include <SDL3/SDL.h>\n");
        w("libs/x/x.h", "#include <not_mine.h>\n");
        w("tests/t.cpp", "#include <doctest/doctest.h>\n");
        let found = detect(t.path(), Toolchain::Linux).unwrap();
        assert_eq!(
            external_includes(t.path(), &found),
            ["vector", "raylib.h", "SDL3/SDL.h", "iostream", "fmt/core.h"]
        );
        assert_eq!(include_of("#include <a/b.h>"), Some("a/b.h".into()));
        assert_eq!(include_of("# include \"x.h\" // c"), Some("x.h".into()));
        assert_eq!(include_of("// #include <no.h>"), None);
        assert_eq!(include_of("#define include"), None);
    }

    #[test]
    fn find_package_calls() {
        let t = tree(&[]);
        let w = |f: &str, text: &str| {
            let p = t.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        w(
            "CMakeLists.txt",
            "cmake_minimum_required(VERSION 3.16)\n\
             find_package(SDL3 REQUIRED CONFIG)\nFIND_PACKAGE ( fmt )\n\
             # find_package(Commented)\nfind_package(Optional QUIET)\n\
             find_package(Wanted QUIET REQUIRED)\nfind_package(${DEP})\n\
             pkg_find_package(NotIt)\nfind_package(\n  glm\n  CONFIG\n)\n",
        );
        w(
            "src/CMakeLists.txt",
            "find_package(fmt REQUIRED)\nfind_package(Threads)\n",
        );
        w("build/CMakeLists.txt", "find_package(Generated)\n");
        w("third_party/x/CMakeLists.txt", "find_package(Vendored)\n");
        let found = cmake_find_packages(t.path());
        let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["SDL3", "fmt", "Wanted", "glm", "Threads"]);
        let r = cxpm_registry::Registry::builtin();
        let names: Vec<(String, Option<String>)> = ["SDL3", "fmt", "Threads", "Boost", "OpenGL"]
            .iter()
            .map(|s| (s.to_string(), None))
            .collect();
        let (libs, missing) = cmake_libraries(&r, &names);
        let libs: Vec<&str> = libs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(libs, ["sdl3", "fmt"]);
        assert_eq!(missing, ["Boost"]);
    }

    #[test]
    fn the_version_a_project_was_written_for() {
        let t = tree(&["CMakeLists.txt"]);
        fs::write(
            t.path().join("CMakeLists.txt"),
            "find_package(SFML 2.6 REQUIRED COMPONENTS graphics)\nfind_package(fmt CONFIG)\n",
        )
        .unwrap();
        let found = cmake_find_packages(t.path());
        assert_eq!(
            found,
            [
                ("SFML".to_string(), Some("2.6".to_string())),
                ("fmt".to_string(), None)
            ]
        );
        let r = cxpm_registry::Registry::builtin();
        let (libs, _) = cmake_libraries(&r, &found);
        assert_eq!(libs[0], ("sfml".to_string(), "2.6.2".to_string()));

        // Code without a build file: SFML 2's event loop picks SFML 2.
        let latest = r.get("sfml").unwrap().latest().unwrap().to_string();
        let code = |text: &str| {
            let t = tree(&["main.cpp"]);
            fs::write(t.path().join("main.cpp"), text).unwrap();
            let mut libs = vec![("sfml".to_string(), latest.clone())];
            older_versions_for_code(t.path(), &r, &mut libs);
            libs[0].1.clone()
        };
        assert_eq!(code("while (window.pollEvent(event)) {}"), "2.6.2");
        assert_eq!(code("while (const auto e = window.pollEvent()) {}"), latest);
        assert_eq!(code("int main() {}"), latest);
    }

    #[test]
    fn other_build_systems() {
        assert_eq!(
            other_build_system(tree(&["meson.build", "a.c"]).path())
                .unwrap()
                .1,
            "meson setup build && meson compile -C build"
        );
        assert_eq!(
            other_build_system(tree(&["Makefile", "a.cpp"]).path())
                .unwrap()
                .0,
            "a Makefile"
        );
        assert_eq!(
            other_build_system(tree(&["Game.sln"]).path()).unwrap().0,
            "Visual Studio (.sln)"
        );
        assert!(other_build_system(tree(&["main.cpp"]).path()).is_none());
    }

    #[test]
    fn one_program_per_main() {
        let t = tree(&[]);
        let w = |f: &str, text: &str| {
            let p = t.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        w(
            "ex1.cpp",
            "#include \"util.h\"\nint main() { return twice(1); }\n",
        );
        w(
            "ex2.orig.cpp",
            "int\nmain(int argc, char** argv) { return 0; }\n",
        );
        w(
            "util.cpp",
            "// int main() is in the exercises\nint twice(int x) { return 2 * x; }\n",
        );
        w("util.h", "int twice(int);\n");
        let e = detect(t.path(), Toolchain::Linux).unwrap();
        assert_eq!(
            e.targets("pkg"),
            [
                (
                    "ex1".to_string(),
                    vec!["ex1.cpp".to_string(), "util.cpp".to_string()]
                ),
                (
                    "ex2-orig".to_string(),
                    vec!["ex2.orig.cpp".to_string(), "util.cpp".to_string()]
                ),
            ]
        );
        // One main: a single program named after the package, with the globs.
        let single = detect(tree(&["main.cpp", "a.cpp"]).path(), Toolchain::Linux).unwrap();
        assert_eq!(
            single.targets("pkg"),
            [("pkg".to_string(), vec!["*.cpp".to_string()])]
        );
        assert!(matches("src/a/b.cpp", &["src/**/*.cpp".to_string()]));
        assert!(matches("x.cpp", &["*.cpp".to_string()]));
        assert!(!matches("src/x.cpp", &["*.cpp".to_string()]));
        assert!(matches(
            "libs/glad/src/glad.c",
            &["libs/glad/src/*.c".to_string()]
        ));
    }

    #[test]
    fn hints_for_failed_builds() {
        let t = tree(&["Backend_impl.hpp", "include/Util/Math.h"]);
        fs::write(
            t.path().join("main.cpp"),
            "#include \"Backend_Impl.hpp\"\n#include \"util/math.h\"\n#include <termios.h>\n#include <vector>\n\
             #ifndef _WIN32\n#include <poll.h>\n#endif\n",
        )
        .unwrap();
        let hints = failure_hints(t.path(), true);
        if cfg!(target_os = "linux") {
            assert!(
                hints[0]
                    .contains("includes \"Backend_Impl.hpp\", but the file is Backend_impl.hpp"),
                "{hints:?}"
            );
            assert!(
                hints[1].contains("but the file is include/Util/Math.h"),
                "{hints:?}"
            );
        }
        let last = hints.last().unwrap();
        assert!(
            last.contains("uses termios.h, which Windows doesn't have"),
            "{last}"
        );
        assert!(
            !last.contains("poll.h"),
            "guarded by #ifndef _WIN32: {last}"
        );
        assert!(
            failure_hints(t.path(), false)
                .iter()
                .all(|h| !h.contains("termios"))
        );
    }

    #[test]
    fn includes_of_libraries_the_project_lacks() {
        let t = tree(&[
            "src/main.cpp",
            "src/util.h",
            "src/app.cpp",
            "include/raylib.h",
        ]);
        fs::write(
            t.path().join("src/main.cpp"),
            "#include <fmt/core.h>\n#include <nlohmann/json.hpp>\n#include \"util.h\"\n\
             #include <raylib.h>\n#include <vector>\n",
        )
        .unwrap();
        fs::write(
            t.path().join("src/app.cpp"),
            "#include <nlohmann/json_fwd.hpp>\n#include <zlib.h>\n",
        )
        .unwrap();
        let registry = cxpm_registry::Registry::builtin();
        let mut files = code_files(t.path());
        files.sort();
        let found = missing_libraries(t.path(), &files, &registry, &["fmt"], |h| h == "zlib.h");
        // One hint per library (the first file names it); fmt: a dependency;
        // raylib.h: in the project; zlib.h: the system's.
        assert_eq!(
            found,
            vec![(
                "src/app.cpp".to_string(),
                "nlohmann/json_fwd.hpp".to_string(),
                "nlohmann-json".to_string()
            )]
        );
    }

    #[test]
    fn code_in_a_windows_code_page_is_read_too() {
        let t = tree(&["main.cpp"]);
        // "é" in Windows-1252, then an include: not valid UTF-8.
        fs::write(
            t.path().join("main.cpp"),
            b"// caf\xe9\n#include <GLFW/glfw3.h>\nint main() {}\n",
        )
        .unwrap();
        let e = detect(t.path(), Toolchain::Linux).unwrap();
        assert_eq!(external_includes(t.path(), &e), ["GLFW/glfw3.h"]);
    }

    #[test]
    fn linux_system_headers_name_their_package() {
        use crate::doctor::Manager;
        let hint = system_header_hint(&["GL/glew.h", "GL/gl.h"], Some(Manager::Apt)).unwrap();
        assert_eq!(
            hint,
            "this code uses GL/gl.h, GL/glew.h, which come from your system, not a library cxpm \
             downloads: sudo apt install libgl-dev libglew-dev"
        );
        let arch = system_header_hint(&["GL/glew.h"], Some(Manager::Pacman)).unwrap();
        assert!(arch.ends_with("sudo pacman -S --needed glew"), "{arch}");
        // GLU and GLUT come from the registry when the system lacks them.
        assert!(system_header_hint(&["GL/glu.h", "GL/glut.h"], Some(Manager::Apt)).is_none());
        assert!(system_header_hint(&["vector"], Some(Manager::Apt)).is_none());
    }

    #[test]
    fn system_first_headers_go_to_one_side() {
        let includes: Vec<String> = ["GL/gl.h", "GL/glu.h", "GL/glut.h", "raylib.h"]
            .map(String::from)
            .to_vec();
        // The system has GLU but not GLUT.
        let (registry, system) = split_system_first(&includes, |h| h == "GL/glu.h");
        assert_eq!(registry, ["GL/gl.h", "GL/glut.h", "raylib.h"]);
        assert_eq!(system, ["GL/gl.h", "GL/glu.h", "raylib.h"]);
        assert_eq!(crate::links::linux_libs_for(&system), ["GL", "GLU"]);
        // Nothing installed: both from the registry, no system GLU to link.
        let (registry, system) = split_system_first(&includes, |_| false);
        assert_eq!(registry, ["GL/gl.h", "GL/glu.h", "GL/glut.h", "raylib.h"]);
        assert_eq!(crate::links::linux_libs_for(&system), ["GL"]);
        // GLEW's header includes GL/glu.h: GLU comes along.
        let glew = vec!["GL/glew.h".to_string()];
        let (registry, _) = split_system_first(&glew, |_| false);
        assert_eq!(registry, ["GL/glew.h", "GL/glu.h"]);
        let (_, system) = split_system_first(&glew, |_| true);
        assert_eq!(crate::links::linux_libs_for(&system), ["GLEW", "GLU"]);
    }

    #[test]
    fn glu_stays_with_the_system_where_the_recipe_cannot_build() {
        let registry = cxpm_registry::Registry::builtin();
        // macOS: the glu recipe is unsupported, so GL/glu.h is the system's.
        assert!(system_has(
            &registry,
            "no-such-compiler-cxpm",
            Toolchain::Macos,
            "GL/glu.h"
        ));
        // Linux, without a compiler that finds it: the registry's glu.
        assert!(!system_has(
            &registry,
            "no-such-compiler-cxpm",
            Toolchain::Linux,
            "GL/glu.h"
        ));
    }

    #[cfg(unix)]
    #[test]
    fn the_compiler_is_asked_for_headers() {
        assert!(compiler_finds("c++", "vector"));
        assert!(!compiler_finds("c++", "cxpm/no-such-header.h"));
        assert!(!compiler_finds("no-such-compiler-cxpm", "vector"));
    }

    #[test]
    fn other_code_folders_and_empty_folders() {
        let t = tree(&[
            "main.cpp",
            "engine/render.cpp",
            "engine/render.hpp",
            "docs/a.cpp",
        ]);
        let e = detect(t.path(), Toolchain::Linux).unwrap();
        assert_eq!(e.sources, ["*.cpp", "engine/**/*.cpp"]);
        assert!(detect(tree(&["README.md"]).path(), Toolchain::Linux).is_none());
        assert!(detect(tree(&[]).path(), Toolchain::Linux).is_none());
    }
}
