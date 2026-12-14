//! `cxpm build` / `cxpm run` / `cxpm test`: install dependencies, then build
//! with the chosen backend.

use crate::deps::{self, Deps};
use crate::project::{BuildOpts, Project, write_if_changed};
use anyhow::{Context, Result, anyhow, bail};
use cxpm_build::{TargetKind, TargetSpec, cmake};
use cxpm_emit::CompileCommand;
use cxpm_manifest::Backend;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// What to build.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    /// Libraries and binaries (the `default` ninja targets).
    Default,
    /// Test programs (and what they need).
    Tests,
}

pub struct Built {
    pub package: String,
    pub root: PathBuf,
    /// Runnable programs: (name, absolute path). Binaries or tests, per goal.
    pub programs: Vec<(String, PathBuf)>,
}

pub fn build(opts: &BuildOpts, backend_args: Vec<String>) -> Result<Built> {
    let built = build_here(opts, backend_args)?;
    // F5 in VS Code debugs the programs of a debug build.
    if !opts.release
        && crate::vscode::wanted(&built.root, std::env::var("TERM_PROGRAM").ok().as_deref())
    {
        let cxx = std::env::var("CXX").unwrap_or_else(|_| "c++".to_string());
        let toolchain = crate::existing::Toolchain::current(&cxx);
        if let Err(e) =
            crate::vscode::write(&built.root, &built.programs, &built.package, toolchain)
        {
            eprintln!("warning: couldn't write .vscode/launch.json: {e:#}");
        }
    }
    Ok(built)
}

fn build_here(opts: &BuildOpts, backend_args: Vec<String>) -> Result<Built> {
    let cwd = std::env::current_dir()?;
    let own = crate::project::find_root(&cwd)
        .is_err()
        .then(|| crate::own_build::detect(&cwd))
        .flatten();
    let Some(kind) = own else {
        return build_project(Project::load_or_detect(opts, backend_args)?);
    };
    eprintln!("No cxpm.toml here: building with {}.", kind.describe());
    let failed = match crate::own_build::run(kind, &cwd) {
        Ok(()) => {
            return Ok(Built {
                package: crate::existing::package_name(&cwd),
                programs: crate::own_build::programs(&cwd),
                root: cwd,
            });
        }
        Err(e) => e,
    };
    eprintln!("  {failed:#}: building the sources directly instead.");
    build_project(Project::load_or_detect(opts, backend_args)?).map_err(|e| {
        e.context(format!(
            "{failed:#}, and building the sources directly failed too"
        ))
    })
}

fn build_project(project: Project) -> Result<Built> {
    let deps = deps::install(&project, false)?;
    let programs = match project.backend {
        Backend::Native => build_native(&project, deps, Goal::Default)?,
        Backend::Cmake => build_cmake(&project, &deps)?,
    };
    Ok(Built {
        package: project.manifest.package.name.clone(),
        root: project.root.clone(),
        programs,
    })
}

/// The project's targets, plus one test per `tests/*.cpp` file when
/// `cxpm.toml` declares no test targets.
pub(crate) fn project_specs(project: &Project) -> Result<Vec<TargetSpec>> {
    if let Some(file) = &project.script {
        return Ok(vec![crate::script::target(project, file)]);
    }
    let mut targets = project.manifest.effective_targets();
    if project.manifest.targets.is_empty() && project.root.join("include").is_dir() {
        // The default program (`src/**/*.cpp`) uses an `include/` folder,
        // like `cxpm init` does when it finds one in existing code.
        for t in targets.values_mut() {
            t.include.push("include".into());
        }
    }
    let has_tests = targets
        .values()
        .any(|t| t.kind == cxpm_manifest::TargetKind::Test);
    // Header folders of the project's programs and libraries, for tests found
    // in tests/ (they already link the same `link = [...]` libraries).
    let mut project_include: Vec<String> = Vec::new();
    for t in targets.values() {
        for inc in &t.include {
            if !project_include.contains(inc) {
                project_include.push(inc.clone());
            }
        }
    }
    let mut specs: Vec<TargetSpec> = targets
        .into_iter()
        .map(|(name, t)| TargetSpec {
            name,
            kind: match t.kind {
                cxpm_manifest::TargetKind::Bin => TargetKind::Bin,
                cxpm_manifest::TargetKind::Lib => TargetKind::Lib,
                cxpm_manifest::TargetKind::Test => TargetKind::Test,
            },
            root: PathBuf::new(),
            package: None,
            sources: t.sources,
            include: t.include,
        })
        .collect();

    let tests_dir = project.root.join("tests");
    if !has_tests && tests_dir.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(&tests_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "cpp"))
            .collect();
        files.sort();
        for file in files {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let name: String = stem
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            specs.push(TargetSpec {
                name,
                kind: TargetKind::Test,
                root: PathBuf::new(),
                package: None,
                sources: vec![format!(
                    "tests/{}",
                    file.file_name().unwrap().to_string_lossy()
                )],
                include: project_include.clone(),
            });
        }
    }
    Ok(specs)
}

fn build_native(project: &Project, deps: Deps, goal: Goal) -> Result<Vec<(String, PathBuf)>> {
    let root = &project.root;
    let mut specs = project_specs(project)?;
    specs.extend(deps.native);
    let wanted = match goal {
        Goal::Default => TargetKind::Bin,
        Goal::Tests => TargetKind::Test,
    };
    if goal == Goal::Tests && !specs.iter().any(|s| s.kind == TargetKind::Test) {
        bail!(
            "no tests found. Put test programs in tests/*.cpp (one program per file), \
             or add a target with `type = \"test\"` to cxpm.toml"
        );
    }

    // `link = [...]`: prebuilt libraries in the project and system libraries.
    let mut prebuilt = deps.prebuilt;
    let entries: Vec<String> = project
        .manifest
        .targets
        .values()
        .flat_map(|t| t.link.iter().cloned())
        .collect();
    let links = crate::links::resolve(root, &entries)?;
    prebuilt.libs.extend(links.files.iter().cloned());
    prebuilt.link.extend(links.args);

    let mut plan = cxpm_build::plan(root, &specs, &prebuilt, &project.cfg, &project.cxx)?;
    plan.cc = project.cc.clone();
    if plan
        .targets
        .iter()
        .any(|t| t.sources.iter().any(|s| cxpm_build::is_c_source(s)))
    {
        plan.c_only = cxpm_build::old_c_flags(crate::project::is_clang(&plan.cc));
    }
    if project.cfg.mingw {
        plan.flags
            .ldflags
            .extend(crate::project::mingw_link_extras(&project.cxx));
    }
    let ninja_file = plan.build_dir.join("build.ninja");
    write_if_changed(&root.join(&ninja_file), &cxpm_build::generate_ninja(&plan))?;

    let directory = root.display().to_string();
    let mut editor_names = std::collections::HashMap::new();
    let mut commands: Vec<CompileCommand> = plan
        .compile_invocations()
        .into_iter()
        .map(|i| CompileCommand {
            directory: directory.clone(),
            file: i.file.display().to_string(),
            arguments: i.arguments,
            output: i.output.display().to_string(),
        })
        .collect();
    if project.cfg.mingw {
        for c in &mut commands {
            let Some(compiler) = c.arguments.first_mut() else {
                continue;
            };
            let named = editor_names
                .entry(compiler.clone())
                .or_insert_with(|| crate::project::editor_compiler(compiler));
            if let Some(named) = named {
                *compiler = named.clone();
            }
        }
    }
    write_if_changed(
        &root.join("compile_commands.json"),
        &cxpm_emit::compile_commands_json(&commands),
    )?;
    if let Some(file) = &project.script {
        crate::script::write_editor_db(file, root, &commands);
    }

    let mut ninja = Command::new(crate::ninja::path()?);
    // current_dir, not `-C`: same effect without the "Entering directory" line.
    ninja.current_dir(root).arg("-f").arg(&ninja_file);
    if goal == Goal::Tests {
        ninja.args(
            plan.targets
                .iter()
                .filter(|t| t.kind == TargetKind::Test)
                .map(|t| &t.output),
        );
    }
    let status = ninja
        // Build progress goes to stderr so `cxpm run` stdout is only the program's.
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| anyhow::Error::new(e).context("running ninja"))?;
    if !status.success() {
        print_failure_hints(project);
        bail!("build failed");
    }
    if cfg!(windows)
        && plan
            .flags
            .cflags
            .iter()
            .any(|c| c.starts_with("-fsanitize="))
    {
        // Next to the programs this build made (`build` skips the tests).
        for t in plan.targets.iter().filter(|t| t.kind == wanted) {
            if let Some(dir) = root.join(&t.output).parent() {
                copy_sanitizer_runtime(&project.cxx, dir)?;
            }
        }
    }
    if cfg!(windows) && !links.files.is_empty() {
        // DLLs of prebuilt libraries, so the programs start from anywhere.
        let dirs = crate::links::dll_dirs(&links.files);
        for t in plan.targets.iter().filter(|t| t.kind == wanted) {
            if let Some(dir) = root.join(&t.output).parent() {
                crate::links::copy_dlls(&dirs, dir)?;
            }
        }
    }
    Ok(plan
        .targets
        .iter()
        .filter(|t| t.kind == wanted)
        .map(|t| (t.name.clone(), root.join(&t.output)))
        .collect())
}

/// Windows: programs built with AddressSanitizer need its runtime DLL, which
/// LLVM doesn't put on PATH. Copy it next to them (once per folder).
pub(crate) fn copy_sanitizer_runtime(cxx: &str, dir: &Path) -> Result<()> {
    let is_runtime = |p: &Path| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("clang_rt.asan_dynamic") && name.ends_with(".dll")
    };
    let has_runtime = |d: &Path| -> Vec<PathBuf> {
        fs::read_dir(d)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| is_runtime(p))
                    .collect()
            })
            .unwrap_or_default()
    };
    if !has_runtime(dir).is_empty() {
        return Ok(());
    }
    let print = |flag: &str| -> Option<PathBuf> {
        let out = Command::new(cxx).arg(flag).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !text.is_empty()).then(|| PathBuf::from(text))
    };
    let candidates = [
        print("-print-runtime-dir"),
        print("-print-resource-dir").map(|r| r.join("lib").join("windows")),
    ];
    let Some(dll) = candidates
        .into_iter()
        .flatten()
        .flat_map(|d| has_runtime(&d))
        .next()
    else {
        bail!(
            "AddressSanitizer's runtime DLL (clang_rt.asan_dynamic*.dll) isn't in LLVM's \
             folders. Reinstall LLVM, or set `sanitize = false` in cxpm.toml"
        );
    };
    fs::copy(&dll, dir.join(dll.file_name().unwrap()))
        .with_context(|| format!("copying {}", dll.display()))?;
    Ok(())
}

/// After a failed build: what in the code likely caused it. First registry
/// libraries it includes but doesn't have, with the line that adds them
/// (agents and newcomers write the `#include` and forget the library).
fn print_failure_hints(project: &Project) {
    let root = &project.root;
    let files = match &project.script {
        Some(file) => vec![file.clone()],
        None => crate::existing::code_files(root),
    };
    let m = &project.manifest;
    let have: Vec<&str> = m
        .dependencies
        .keys()
        .chain(m.dev_dependencies.keys())
        .map(String::as_str)
        .collect();
    if let Ok(registry) = deps::registry(deps::Refresh::Never) {
        let missing = crate::existing::missing_libraries(root, &files, &registry, &have, |h| {
            crate::existing::compiler_finds(&project.cxx, h)
        });
        for (file, include, name) in missing {
            let fix = match project.script {
                Some(_) => format!("add `// cxpm: {name}` to the file"),
                None => format!("cxpm add {name}"),
            };
            eprintln!("hint: {file} includes <{include}>, from the {name} library: {fix}");
        }
    }
    if project.script.is_none() {
        for hint in crate::existing::failure_hints(root, cfg!(windows)) {
            eprintln!("hint: {hint}");
        }
    }
}

fn build_cmake(project: &Project, deps: &Deps) -> Result<Vec<(String, PathBuf)>> {
    let root = &project.root;
    if !root.join("CMakeLists.txt").is_file() {
        bail!(
            "the cmake backend needs a CMakeLists.txt in {}.\n\
             For a cxpm-only project, set `backend = \"native\"` under [build] in cxpm.toml",
            root.display()
        );
    }
    let mut prefixes = deps.cmake_prefixes.clone();
    prefixes.extend(crate::packages::generate(project, deps)?);
    let build_dir = project.build_dir();
    let mut args = cmake::configure_args(
        &project.cfg,
        cmake::Role::Project,
        &prefixes,
        None,
        cfg!(windows) && !project.cfg.mingw,
    );
    args.push(crate::ninja::cmake_arg()?);
    // C written for older compilers (a project's own, or a library it
    // downloads itself) builds with warnings instead of errors. CMake's C
    // compiler is $CC, or `cc`; `_INIT` keeps CMake's own defaults.
    let cmake_cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    args.push(format!(
        "-DCMAKE_C_FLAGS_INIT={}",
        cxpm_build::old_c_flags(crate::project::is_clang(&cmake_cc)).join(" ")
    ));
    // Vendored copies of GLFW (in many OpenGL tutorials) skip their example
    // and test programs; projects without GLFW ignore these.
    args.extend(
        ["GLFW_BUILD_EXAMPLES", "GLFW_BUILD_TESTS", "GLFW_BUILD_DOCS"]
            .map(|o| format!("-D{o}=OFF")),
    );
    // Every library cxpm provided, at the end of every link line, and on
    // Windows the system libraries the code's #includes need (ws2_32).
    let group = !cfg!(target_os = "macos") && (!cfg!(windows) || project.cfg.mingw);
    let mut link_all = deps.prebuilt.link.clone();
    if cfg!(windows) {
        let includes =
            crate::existing::external_includes(root, &crate::existing::Existing::default());
        for lib in crate::links::windows_libs_for(&includes) {
            let flag = format!("-l{lib}");
            if !link_all.contains(&flag) {
                link_all.push(flag);
            }
        }
    }
    if let Some(arg) = cmake::link_all_arg(&build_dir, &link_all, group)? {
        args.push(arg);
    }
    let program = crate::ninja::cmake_for(root)?;
    cmake::build_with(&program, root, &build_dir, &args, false, false).map_err(|e| {
        let text = e.to_string();
        if text.contains("may not be set to OLD behavior") {
            eprintln!(
                "hint: this project (or a library it includes) asks for CMake behavior \
                 that CMake 4 removed: build it with CMake 3.31, or update that library"
            );
        }
        print_failure_hints(project);
        anyhow!("{e}")
    })?;

    let db = build_dir.join("compile_commands.json");
    if let Ok(text) = fs::read_to_string(&db) {
        write_if_changed(&root.join("compile_commands.json"), &text)?;
    }
    executables(&build_dir)
}

/// Executables CMake produced, found by walking the build dir. Named
/// without `.exe` on Windows.
fn executables(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if path.is_dir() {
            if name != "CMakeFiles" {
                found.extend(executables(&path)?);
            }
        } else if is_executable(&path)? {
            let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
            found.push((name, path));
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)?.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn is_executable(path: &Path) -> Result<bool> {
    Ok(path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

/// Leaks LeakSanitizer finds inside system libraries (not the program's
/// code) and can't be fixed by it: D-Bus, fonts, X11, graphics drivers.
const LSAN_SUPPRESSIONS: &str = "\
# Leaks in system libraries, not in your program (written by cxpm).
leak:libdbus
leak:SDL_DBus_Init
leak:libfontconfig
leak:libX11
leak:libxcb
leak:libGLX
leak:libGL.so
leak:libEGL
leak:_dri.so
leak:libnvidia
leak:libasound
leak:libpulse
leak:libwayland
leak:libglib
";

/// A command that starts a built program. On Linux, LeakSanitizer (on in
/// debug builds) skips leaks of system libraries unless LSAN_OPTIONS says
/// otherwise.
fn program(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    if cfg!(target_os = "linux")
        && std::env::var_os("LSAN_OPTIONS").is_none()
        && let Some(dir) = path.parent()
    {
        let file = dir.join("cxpm-lsan-suppressions.txt");
        if write_if_changed(&file, LSAN_SUPPRESSIONS).is_ok() {
            cmd.env(
                "LSAN_OPTIONS",
                // Quoted: the path may contain spaces.
                format!("suppressions=\"{}\":print_suppressions=0", file.display()),
            );
        }
    }
    cmd
}

pub fn run(target: Option<String>, opts: &BuildOpts, args: &[String], watch: bool) -> Result<()> {
    if watch {
        return crate::watch::watch(&watch_roots(target.as_deref())?, || {
            let path = build_for_run(target.clone(), opts)?;
            let child = program(&path)
                .args(args)
                .spawn()
                .with_context(|| format!("running {}", path.display()))?;
            Ok(Some(child))
        });
    }
    let path = build_for_run(target, opts)?;
    let status = program(&path)
        .args(args)
        .status()
        .with_context(|| format!("running {}", path.display()))?;
    std::process::exit(status.code().unwrap_or(1));
}

/// What `--watch` watches: the project, or a single file's folder (not its
/// subfolders: a script may live somewhere big, like the home folder).
fn watch_roots(target: Option<&str>) -> Result<Vec<crate::watch::Root>> {
    Ok(vec![match target {
        Some(file) if crate::script::is_script(file) => crate::watch::Root {
            dir: std::path::absolute(file)?
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            recursive: false,
        },
        _ => crate::watch::Root {
            dir: crate::project::find_root(&std::env::current_dir()?)?,
            recursive: true,
        },
    }])
}

/// Build, then pick the program `cxpm run` should start.
fn build_for_run(target: Option<String>, opts: &BuildOpts) -> Result<PathBuf> {
    let (built, target) = match target {
        Some(file) if crate::script::is_script(&file) => {
            (build_project(crate::script::project(&file, opts)?)?, None)
        }
        target => (build(opts, Vec::new())?, target),
    };
    let names = || {
        built
            .programs
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let find = |name: &str| built.programs.iter().find(|(n, _)| n == name);

    let (_, path) = match &target {
        Some(name) => find(name)
            .with_context(|| format!("no binary target named `{name}` (available: {})", names()))?,
        None => match (find(&built.package), built.programs.as_slice()) {
            (Some(bin), _) => bin,
            (None, [only]) => only,
            (None, []) => bail!("the build made no program to run"),
            (None, _) => bail!("several binary targets; pick one: cxpm run <{}>", names()),
        },
    };
    Ok(path.clone())
}

/// `cxpm test --watch`: run the tests now and after every change.
pub fn test_watch(
    filter: Option<String>,
    opts: &BuildOpts,
    verbose: bool,
    args: &[String],
) -> Result<()> {
    crate::watch::watch(&watch_roots(None)?, || {
        test(filter.clone(), opts, verbose, args)?;
        Ok(None)
    })
}

/// Build the test programs, run each one (optionally only names containing
/// `filter`), and report. Output is shown for failing tests, or all with `verbose`.
pub fn test(
    filter: Option<String>,
    opts: &BuildOpts,
    verbose: bool,
    args: &[String],
) -> Result<()> {
    let project = Project::load_or_detect(opts, Vec::new())?;
    let deps = deps::install(&project, false)?;
    if project.backend == Backend::Cmake {
        build_cmake(&project, &deps)?;
        let mut ctest = Command::new("ctest");
        ctest
            .arg("--test-dir")
            .arg(project.build_dir())
            .arg("--output-on-failure");
        if let Some(f) = &filter {
            ctest.args(["-R", f]);
        }
        let status = ctest.status().context("running ctest")?;
        if !status.success() {
            bail!("tests failed");
        }
        return Ok(());
    }

    let tests = build_native(&project, deps, Goal::Tests)?;
    let selected: Vec<_> = tests
        .iter()
        .filter(|(name, _)| filter.as_ref().is_none_or(|f| name.contains(f.as_str())))
        .collect();
    if selected.is_empty() {
        bail!("no tests match `{}`", filter.unwrap_or_default());
    }

    let mut failed = Vec::new();
    for (name, path) in &selected {
        let start = Instant::now();
        let out = program(path)
            .args(args)
            .current_dir(&project.root)
            .output()
            .with_context(|| format!("running {}", path.display()))?;
        let ms = start.elapsed().as_millis();
        let ok = out.status.success();
        eprintln!("  {} {name} ({ms} ms)", if ok { "PASS" } else { "FAIL" });
        if !ok || verbose {
            for stream in [&out.stdout, &out.stderr] {
                for line in String::from_utf8_lossy(stream).lines() {
                    eprintln!("       {line}");
                }
            }
        }
        if !ok {
            failed.push(name.as_str());
        }
    }
    let passed = selected.len() - failed.len();
    eprintln!("  {passed} passed, {} failed", failed.len());
    if !failed.is_empty() {
        bail!("failing tests: {}", failed.join(", "));
    }
    Ok(())
}

pub fn install(opts: &BuildOpts, update: bool) -> Result<()> {
    let project = Project::load_or_detect(opts, Vec::new())?;
    deps::install(&project, update)?;
    let n = project.manifest.dependencies.len() + project.manifest.dev_dependencies.len();
    eprintln!(
        "  {n} direct dependenc{} ready",
        if n == 1 { "y" } else { "ies" }
    );
    Ok(())
}
