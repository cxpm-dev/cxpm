# cxpm

A fast, all-in-one toolchain for C++, inspired by Bun: one binary to create,
build, run and manage dependencies of C++ projects.

> **Status: Phase 1.** Dependencies from git, tarballs and local paths, a
> lockfile, a shared cache, and a CMake backend for existing projects.
> The package registry (`cxpm add fmt`) is next.

## Quick start

```sh
cxpm init hello
cd hello
cxpm run
```

Requires a C++ compiler (`c++`, or set `CXX`) and [ninja](https://ninja-build.org).
Dependencies also use `git`, `curl`, `tar` and, for CMake-based packages, `cmake`.

## Commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N]` | Create `cxpm.toml`, `src/main.cpp`, `.gitignore` |
| `cxpm build [--release] [--static] [--lto] [--backend B] [-- args]` | Build. Args after `--` go straight to the backend |
| `cxpm run [target] [build flags] [-- args]` | Build, then run a binary. Args after `--` go to the program |
| `cxpm install [build flags]` | Fetch and build dependencies only, following `cxpm.lock` |
| `cxpm update [build flags]` | Like `install`, but re-resolve every dependency and rewrite `cxpm.lock` |

Build progress goes to stderr, so `cxpm run` stdout contains only your program's output.
Every build writes `compile_commands.json` to the project root for clangd and IDEs.

## cxpm.toml

```toml
[package]
name = "calc"
version = "0.1.0"
std = "c++23"            # default c++20

[build]
backend = "native"       # default "cmake" (needs a CMakeLists.txt)

# Optional. Without [targets], the package is one binary built from src/**/*.cpp.
[targets.mathlib]
type = "lib"
sources = ["lib/**/*.cpp"]
include = ["lib/include"]

[targets.calc]
type = "bin"             # sources default to src/**/*.cpp
```

Every binary links every library in the package, and library include
directories are visible to all targets.

## Dependencies

```toml
[dependencies]
spdlog  = { git = "https://github.com/gabime/spdlog", tag = "v1.14.1" }   # or branch / rev
fmt     = { url = "https://github.com/fmtlib/fmt/archive/refs/tags/11.0.2.tar.gz",
            sha256 = "6cb1e6d37bdcb756dbbe59be438790db409cdb4868c66e888d5df9f13f7c027f",
            cmake-args = ["-DFMT_TEST=OFF"] }
mylib   = { path = "../mylib" }
```

- **Where they come from:** straight from upstream (git repos, release tarballs).
  Tarballs must have a `sha256`; leave it out once and cxpm prints the value to add.
- **`cxpm.lock`** records the exact commit or checksum of every package, so the
  same lockfile always builds the same code. Commit it. `cxpm update` moves to newer versions.
- **Shared cache:** sources and CMake builds live in `~/.cxpm` (or `$CXPM_HOME`),
  shared by all projects. Once something is cached, builds need no network.
- **How each dependency is built:**
  - has `cxpm.toml`: its library targets compile inside your build, with your flags;
  - has `CMakeLists.txt`: built once per configuration as a static library, then linked;
  - neither: treated as header-only (`include/` or the package root).
- **`cmake-args`:** extra options for a CMake dependency. Many libraries build
  their tests or examples unless told not to (e.g. `-DFMT_TEST=OFF`,
  `-DJSON_BuildTests=OFF`, `-DSPDLOG_BUILD_EXAMPLE=OFF`).
- **CMake projects** (`backend = "cmake"`): CMake dependencies are found with
  `find_package` as usual; cxpm passes their locations via `CMAKE_PREFIX_PATH`.

### Current limitations

- Each name can appear once in the dependency tree; two different sources for
  the same name is an error.
- CMake dependencies are linked by their installed static libraries; compile
  definitions and system libraries from their CMake config are not read yet.
- CMake dependencies can't depend on each other yet (e.g. spdlog using an external fmt).
- `backend = "cmake"` projects can only use CMake-based dependencies.
- Tarballs must be a format `tar` understands (`.tar.gz`, `.tar.xz`, ...); no `.zip` yet.

## Flags mean the same thing on every backend

Flags describe *what you want*; each backend translates them:

| cxpm | native | cmake |
|---|---|---|
| `--release` | `-O2 -DNDEBUG` | `-DCMAKE_BUILD_TYPE=Release` |
| `--static` | `-static` | `-DBUILD_SHARED_LIBS=OFF` |
| `--lto` | `-flto` | `-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` |

## Architecture

A straight pipeline of small crates. They never depend on each other; only the CLI connects them.

```
cxpm.toml ─► manifest ─► resolve ⇄ fetch ─► build ─► emit
```

| Crate | Job |
|---|---|
| `crates/manifest` | Parse and write `cxpm.toml` (pure) |
| `crates/resolve` | Dependency graph and `cxpm.lock` (no I/O; tested with fakes) |
| `crates/fetch` | Download git repos and tarballs into the shared store |
| `crates/build` | `BuildConfig` → flags → plan → `build.ninja`; the CMake backend |
| `crates/emit` | `compile_commands.json` (later CMake config, `.pc` files) |
| `crates/cli` | The `cxpm` binary |

## Development

```sh
cargo test --workspace --no-fail-fast
```

- Unit tests live next to the code; generated files are checked with
  [insta](https://insta.rs) snapshots (`crates/*/src/snapshots`). Review changes with `cargo insta review`.
- End-to-end tests (`crates/cli/tests/cli.rs`) build the projects in `tests/fixtures/`.
  They skip if ninja is missing locally, and fail if it is missing in CI.

## Roadmap

| Phase | Scope |
|---|---|
| 0 | Native builds, `init`/`build`/`run`, `compile_commands.json` ✅ |
| 1 | git + tarball dependencies, global store, CMake backend, lockfile ✅ |
| 2 | Registry (a git repo index; sources pulled from upstream), resolver, `cxpm add` |
| 3 | Speed: hardlinked store, parallel fetch, benchmarks in CI |
| 4 | `cxpm test`, `cxpm fmt`, `cxpm export cmake` |
| 5 | Windows / MSVC |

## Community

- Bluesky: [@cxpm.dev](https://bsky.app/profile/cxpm.dev)
- X: [@cxpmdev](https://x.com/cxpmdev)
- Email: hello@cxpm.dev

## License

Licensed under the [Apache License, Version 2.0](LICENSE). Contributions are
welcome from anyone, including AI-assisted ones. See [CONTRIBUTING.md](CONTRIBUTING.md).

"cxpm" is a project name, not a licensed asset: the Apache-2.0 license does not
grant rights to use it for forks or derived products (section 6).
