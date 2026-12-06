# cxpm

A fast, all-in-one toolchain for C++, inspired by Bun: one binary to create,
build, run and (soon) add dependencies to C++ projects.

> **Status: Phase 0.** `init`, `build` and `run` work with the native backend.
> Dependencies, the CMake backend and the package registry are next.

## Quick start

```sh
cxpm init hello
cd hello
cxpm run
```

Requires a C++ compiler (`c++`, or set `CXX`) and [ninja](https://ninja-build.org).

## Commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N]` | Create `cxpm.toml`, `src/main.cpp`, `.gitignore` |
| `cxpm build [--release] [--static] [--lto] [--backend B] [-- args]` | Build. Args after `--` go straight to the backend |
| `cxpm run [target] [build flags] [-- args]` | Build, then run a binary. Args after `--` go to the program |

Build progress goes to stderr, so `cxpm run` stdout contains only your program's output.
Every build writes `compile_commands.json` to the project root for clangd and IDEs.

## cxpm.toml

```toml
[package]
name = "calc"
version = "0.1.0"
std = "c++23"            # default c++20

[build]
backend = "native"       # default "cmake" (coming in Phase 1)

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

## Flags mean the same thing on every backend

Flags describe *what you want*; each backend translates them:

| cxpm | native | cmake (Phase 1) |
|---|---|---|
| `--release` | `-O2 -DNDEBUG` | `-DCMAKE_BUILD_TYPE=Release` |
| `--static` | `-static` | `-DBUILD_SHARED_LIBS=OFF` |
| `--lto` | `-flto` | `-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` |

## Architecture

A straight pipeline of small crates. They never depend on each other; only the CLI connects them.

```
cxpm.toml ─► manifest ─► [resolve] ─► [fetch] ─► build ─► emit
```

| Crate | Job |
|---|---|
| `crates/manifest` | Parse and write `cxpm.toml` (pure) |
| `crates/build` | `BuildConfig` → flags → plan → `build.ninja` |
| `crates/emit` | `compile_commands.json` (later CMake config, `.pc` files) |
| `crates/cli` | The `cxpm` binary |
| `resolve`, `fetch` | Phase 1–2 |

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
| 1 | git + tarball dependencies, global store, CMake backend, lockfile |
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
