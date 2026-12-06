# cxpm

A fast, all-in-one toolchain for C++, inspired by Bun: one binary to create,
build, run and manage dependencies of C++ projects.

> **Status: Phase 5.** `cxpm add fmt` from a built-in registry, git/tarball/path
> dependencies with a lockfile and shared cache, `cxpm test`, `cxpm fmt`, and
> `cxpm export cmake` (so you're never locked in). Linux, macOS and Windows.

## Quick start

```sh
cxpm init hello
cd hello
cxpm add fmt
cxpm run
```

Requires a C++ compiler (`c++`, or set `CXX`) and [ninja](https://ninja-build.org).
Dependencies also use `git`, `curl`, `tar`, and for CMake-based packages
`cmake` and `pkg-config`.

**Windows:** cxpm uses [LLVM](https://github.com/llvm/llvm-project/releases)'s
`clang++` with the Visual Studio C++ libraries (install Visual Studio or its Build
Tools with the C++ workload, and an LLVM release new enough for it; VS 2026 needs
clang 22+). `curl` and `tar` come with Windows 10+. `pkg-config` is optional.
Microsoft's `cl.exe` is not supported yet.

## Commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N]` | Create `cxpm.toml`, `src/main.cpp`, `.gitignore` |
| `cxpm build [--release] [--static] [--lto] [--backend B] [-- args]` | Build. Args after `--` go straight to the backend |
| `cxpm run [target] [build flags] [-- args]` | Build, then run a binary. Args after `--` go to the program |
| `cxpm test [filter] [-v] [-- args]` | Build and run the tests (`tests/*.cpp`, one program per file) |
| `cxpm fmt [--check]` | Format C++ files with clang-format (`--check` for CI) |
| `cxpm export cmake [--force]` | Write a `CMakeLists.txt` that builds the project with plain CMake |
| `cxpm add <pkg>... [--dev] [--git/--path/--url ...]` | Add dependencies to `cxpm.toml` and install them |
| `cxpm remove <pkg>...` | Remove dependencies (alias `rm`) |
| `cxpm search [term]` | List registry packages |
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

# Optional. Without test targets, every tests/*.cpp file is its own test program.
[targets.unit]
type = "test"
sources = ["tests/unit/*.cpp"]
```

Every binary and test links every library in the package, and library include
directories are visible to all targets.

## Tests

```sh
cxpm add --dev catch2     # test frameworks go in [dev-dependencies]
cxpm test                 # builds and runs every tests/*.cpp
cxpm test parser -v       # only tests whose name contains "parser", show all output
```

A test passes when its program exits with 0. Output is shown only for failing
tests (or with `-v`). Tests are not built by `cxpm build`. Dev-dependencies are
only used by your own project, never passed on to packages that depend on it.
With `backend = "cmake"`, `cxpm test` builds and runs `ctest`.

## Leaving cxpm

`cxpm export cmake` writes a `CMakeLists.txt` with your targets, exact source
lists, and `find_package` calls for registry dependencies, then prints the
`cmake` command to build it against the dependencies cxpm already built.

## Dependencies

The quickest way is the registry:

```sh
cxpm search              # list packages (cxpm search json)
cxpm add fmt spdlog      # newest versions; or fmt@10, spdlog@^1.14
cxpm remove spdlog
```

This writes `cxpm.toml`; you can also edit it by hand:

```toml
[dependencies]
fmt     = "11.0.2"                         # registry: same as "^11.0.2"
json    = { version = "^3", cmake-args = ["-DJSON_Diagnostics=ON"] }
mylib   = { git = "https://github.com/me/mylib", tag = "v1.2" }   # or branch / rev
zlib    = { url = "https://example.com/zlib-1.3.1.tar.gz", sha256 = "..." }
local   = { path = "../local" }
```

`cxpm add` takes the same forms: `cxpm add mylib --git URL --tag v1.2`,
`--path ../local`, `--url URL [--sha256 HASH]`, and `--cmake-arg -DX=ON`.
If installing fails, `cxpm.toml` is left as it was.

- **The registry** is an index of recipes: where each release is downloaded
  from upstream, its checksum, CMake options, and what it depends on. It's
  compiled into cxpm (see `registry/index/`); set `CXPM_REGISTRY` to a folder
  of recipe files to use your own. Built in: catch2, cli11, doctest, fmt, glm,
  googletest, magic-enum, nlohmann-json, spdlog, tomlplusplus.
- **Versions** follow Cargo/npm caret rules (`"11"` = `^11` = `>=11.0.0, <12`).
  The solver picks the newest versions that satisfy everyone, and explains who
  asked for what when that's impossible.
- **Where code comes from:** straight from upstream (release tarballs, git
  repos), verified by sha256 or commit. Leave out a tarball's `sha256` once and
  cxpm prints the value to add.
- **`cxpm.lock`** records the exact version and checksum of every package, so the
  same lockfile always builds the same code. Commit it. `cxpm update` moves to newer versions.
- **Shared cache:** sources and CMake builds live in `~/.cxpm` (or `$CXPM_HOME`),
  shared by all projects. Once something is cached, builds need no network.
- **How each dependency is built:**
  - has `cxpm.toml`: its library targets compile inside your build, with your flags;
  - has `CMakeLists.txt`: built once (optimized, with debug info) as a static
    library; its pkg-config file, if any, supplies defines, include paths and
    system libraries; CMake dependencies can `find_package` each other;
  - neither: treated as header-only (`include/` or the package root).
- **`cmake-args`:** extra options for a CMake dependency, added to the recipe's own.
- **CMake projects** (`backend = "cmake"`): CMake dependencies are found with
  `find_package` as usual; cxpm passes their locations via `CMAKE_PREFIX_PATH`.

### Current limitations

- Each name can appear once in the dependency tree; two different sources for
  the same name is an error.
- `backend = "cmake"` projects can only use CMake-based dependencies.
- Registry packages get their dependencies from the recipe only, and may only
  depend on other registry packages.
- Tarballs must be a format `tar` understands (`.tar.gz`, `.tar.xz`, ...); no `.zip` yet.
- Windows uses clang only (no `cl.exe` yet).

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
| `crates/resolve` | Dependency graph, version solver and `cxpm.lock` (no I/O; tested with fakes) |
| `crates/fetch` | Download git repos and tarballs into the shared store |
| `crates/registry` | Recipe format, the built-in index (`registry/index/`), search |
| `crates/build` | `BuildConfig` → flags → plan → `build.ninja`; the CMake backend |
| `crates/emit` | `compile_commands.json` (later CMake config, `.pc` files) |
| `crates/cli` | The `cxpm` binary |

## Development

```sh
cargo test --workspace --no-fail-fast
```

- Unit tests live next to the code; generated files are checked with
  [insta](https://insta.rs) snapshots (`crates/*/src/snapshots`). Review changes with `cargo insta review`.
- End-to-end tests (`crates/cli/tests/`) build the projects in `tests/fixtures/`
  against local git repos, tarballs and registries (no network). They skip if a
  tool is missing locally and fail in CI; run with `CI=1` to be sure.
- `scripts/check-registry.sh` builds and runs a test program for every built-in
  recipe, downloading from upstream (network).
- Plan and status for contributors: [`docs/PLAN.md`](docs/PLAN.md).

## Roadmap

| Phase | Scope |
|---|---|
| 0 | Native builds, `init`/`build`/`run`, `compile_commands.json` ✅ |
| 1 | git + tarball dependencies, global store, CMake backend, lockfile ✅ |
| 2 | Registry with verified recipes, version solver, `cxpm add`/`remove`/`search` ✅ |
| 3 | Speed: parallel fetch, ~10 ms no-op builds, limits enforced by tests ✅ |
| 4 | `cxpm test`, `cxpm fmt`, `cxpm export cmake`, dev-dependencies ✅ |
| 5 | Windows (clang + Visual Studio libraries), tested in CI ✅ |

## Community

- Bluesky: [@cxpm.dev](https://bsky.app/profile/cxpm.dev)
- X: [@cxpmdev](https://x.com/cxpmdev)
- Email: hello@cxpm.dev

## License

Licensed under the [Apache License, Version 2.0](LICENSE). Contributions are
welcome from anyone, including AI-assisted ones. See [CONTRIBUTING.md](CONTRIBUTING.md).

"cxpm" is a project name, not a licensed asset: the Apache-2.0 license does not
grant rights to use it for forks or derived products (section 6).
