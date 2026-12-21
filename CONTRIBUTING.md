# Contributing to cxpm

Thanks for helping. Anyone can contribute: first-timers, experienced C++ and
Rust developers, and people working with AI tools.

## Ways to help

- **Report a bug.** Include the `cxpm.toml`, the command you ran, the full
  output, your OS, and your compiler version (`c++ --version`).
- **Suggest a feature.** Open an issue and describe the problem first, then
  your proposed solution. We will tell you where it fits.
- **Send a pull request.** For anything bigger than a small fix, open an issue
  first so we can agree on the approach before you spend time on it.

## AI-assisted contributions

AI-assisted contributions are welcome, on the same terms as any other:

- **You are the author.** You're responsible for every line you submit, whether
  you typed it, generated it, or both. Read and understand it before opening the PR.
- **It must be tested.** Run the full test suite locally (see below), and add
  tests for the behavior you changed.
- **Say so in the PR description** if a substantial part was generated
  (e.g. "Implemented with Claude Code, reviewed and tested by me"). This helps
  reviewers; it's not held against the PR.
- **Keep PRs focused.** One change per PR. Large generated diffs that touch
  unrelated code will be asked to split.

## Development setup

You need Rust (stable), a C++ compiler, [ninja](https://ninja-build.org),
`cmake`, `pkg-config`, `git`, `curl`, `tar` and `clang-format`.

```sh
cargo test --workspace --no-fail-fast    # everything
cargo fmt --all                          # formatting
cargo clippy --workspace --all-targets -- -D warnings
```

CI runs exactly these on Linux and Windows (clang and MinGW) for every push, and on macOS weekly or when started by hand (`gh workflow run ci.yml`), since macOS minutes cost 10x. A PR is ready to review when all of them pass.

### Snapshot tests

Generated files (ninja files, `compile_commands.json`, manifests) are checked
with [insta](https://insta.rs) snapshots in `crates/*/src/snapshots/`. If you
change what cxpm generates, review and accept the new snapshots:

```sh
cargo install cargo-insta   # once
cargo insta review
```

Commit the updated `.snap` files with your change. Reviewers read the snapshot
diff to see exactly what changed in the output.

### End-to-end tests

`crates/cli/tests/cli.rs` and `deps.rs` run the real `cxpm` binary against
the small projects in `tests/fixtures/`. Dependency tests build local git
repos and tarballs from `tests/fixtures/deps/`, so they never need the network.
To cover a new scenario, add a fixture there rather than generating files
inside the test.

Tests skip locally when a required tool is missing (they print `skipping`
with `--nocapture`), but fail in CI. Run `CI=1 cargo test --workspace` to be
sure nothing was skipped.

### Checks that need the network

- `scripts/check-registry.sh` builds every registry library from upstream. The
  manual "Registry check" GitHub workflow runs it on Linux, macOS and Windows.
- `scripts/check-templates.sh` creates and runs a project from every template
  (also part of the "Registry check" workflow).
- `scripts/check-install.sh` tests `install.sh` offline. The "Release" workflow
  builds cxpm for every platform and tests both install scripts; pushing a
  `v*` tag also publishes the release.

## Importing packages from vcpkg

`scripts/import-vcpkg.py <port>...` turns vcpkg ports into recipes (reusing
vcpkg's SHA-512, nothing is downloaded) and prints why it skipped the ones it
can't convert. Imported recipes get a smoke test only. Push them to a branch
and verify there before merging: `gh workflow run registry.yml --ref <branch>
-f packages="..." -f quick=true`, then without `quick` for Windows.

## Adding a package to the registry

Each package is one file in `registry/index/<name>.toml` plus a small test
program in `registry/tests/<name>.cpp` that prints something and exits 0.

```toml
name = "fmt"
description = "A modern formatting library"
homepage = "https://fmt.dev"
cmake-package = "fmt"            # for find_package (cxpm export cmake)
cmake-targets = ["fmt::fmt"]     # imported targets to link
# cmake-find-args = ["CONFIG", "COMPONENTS", "static"]   # extra find_package arguments, if needed
# Header-only libraries without a CMake package: leave out cmake-package and
# cmake-targets (cxpm generates a package named after the recipe).

[[version]]
version = "11.0.2"
url = "https://github.com/fmtlib/fmt/archive/refs/tags/11.0.2.tar.gz"
sha256 = "6cb1e6d37bdcb756dbbe59be438790db409cdb4868c66e888d5df9f13f7c027f"
cmake-args = ["-DFMT_TEST=OFF", "-DFMT_DOC=OFF"]   # turn off tests/examples/docs
# mirrors = ["https://..."]                        # the same file elsewhere, for when `url` is down
# subdir = "build/cmake"                           # if the CMakeLists.txt or headers are in a subfolder
# sources = ["sqlite3.c"]                          # no usable build system: cxpm compiles these
# include = ["."]                                  # their include folders (default: the package folder)
# dependencies = { other = "^1" }                  # other registry packages

# [version.windows]                                # extra cmake-args on one OS (also .macos, .linux)
# cmake-args = ["-DCURL_USE_SCHANNEL=ON"]
# without = ["mbedtls"]                            # dependencies this OS doesn't need (still locked)
# unsupported = "why"                              # doesn't build on this OS: cxpm says why
# link = ["ws2_32"]                                # system libraries to link (header-only packages)
# defines = ["X"]                                  # compile definitions for code using the package
# [version.mingw] adds to [version.windows] when building with MinGW (gcc),
# [version.msvc] when building with clang + the Visual Studio libraries.
```

Libraries that need system libraries on Linux (X11, Wayland, OpenGL) list them,
so cxpm can print the install command when they're missing; the "Registry
check" workflow installs the `apt` ones:

```toml
[system.linux]
pkg-config = ["x11", "wayland-client"]   # checked with pkg-config --exists
apt = "libx11-dev libwayland-dev"
dnf = "libX11-devel wayland-devel"
pacman = "libx11 wayland"
```

- Download from the upstream release (or use `git` + a full 40-character `rev`).
  Get the checksum with `sha256sum`.
- Find the options that turn off tests, examples and docs in the package's
  `CMakeLists.txt` (`option(...)` lines); many ignore `BUILD_TESTING`.
- Verify with `scripts/check-registry.sh <name>`, and again with
  `CXX=clang++ scripts/check-registry.sh <name>`; both must print `ok`. The
  script also exports the test project to CMake and builds it, which checks
  `cmake-package` and `cmake-targets`.
- Add the library's main headers to `registry/index/headers.txt` (`raylib.h raylib`,
  or a folder: `fmt/ fmt`), so `cxpm run` finds the library from `#include`s.
  `scripts/check-registry.sh` checks each entry exists in the library.
- Add new releases as extra `[[version]]` blocks; keep old ones so existing
  lockfiles keep working.
- Recipes on `main` reach every installed cxpm within an hour (the registry is
  downloaded from this repository), so a merged recipe must work with released
  cxpm versions. A recipe that uses a field older versions don't know is
  skipped by them (they keep the copy built into them), so add new fields only
  where needed.
- A recipe that needs a newer cxpm (a fix it relies on) says so with
  `cxpm = "1.0.0"` at the top: older versions skip it.

## Architecture rules

cxpm is a pipeline of small crates; [How it works](site/docs/src/how-it-works/README.md)
explains what each command does behind the scenes.

```
cxpm.toml ─► manifest ─► resolve ⇄ fetch ─► build ─► emit
                            ▲
                         registry
```

To keep it that way:

- **Crates don't depend on each other.** Only `crates/cli` connects them.
- **Keep logic pure where possible.** Data in, data out; filesystem and
  network access stay at the edges so they can be faked in tests.
- **Flags mean the same thing on every backend.** New options go into
  `BuildConfig`, and each backend translates them in its own `translate` function.

## Licensing of contributions

cxpm is licensed under Apache-2.0. By submitting a contribution you agree it
is licensed under the same terms (Apache-2.0, section 5), and that you have
the right to submit it.

Once the project is hosted publicly, contributors will also be asked to sign
a Contributor License Agreement (CLA) on their first pull request. A bot
handles this automatically, and it takes about a minute.

## Code of conduct

Be kind and constructive. Critique code, not people.
