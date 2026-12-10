# cxpm

**One tool to create, build, run, test and add libraries to C++ projects.**

If you've used `npm`, `cargo` or `bun`, you know the idea: one command makes a
project, one command adds a library, one command runs it. C++ usually needs a
build system, a package manager and a lot of glue between them. cxpm is
all of that in one fast binary:

```sh
cxpm init hello      # make a project
cd hello
cxpm add fmt         # add a library
cxpm run             # build and run it
```

No CMake files to write, no manual downloads, no "how do I link this?".
And if you ever want to leave, `cxpm export cmake` writes a normal
`CMakeLists.txt` for you.

> **Status: early.** It works on Linux, macOS and Windows and is tested on all
> three, but it's young. The built-in registry has 10 popular libraries
> (listed [below](#which-libraries-can-i-add)), and you can add almost any
> other library straight from git or a download link.

---

## Contents

- [Install](#install)
- [Your first project](#your-first-project)
- [Run a single file](#run-a-single-file)
- [Adding libraries](#adding-libraries)
- [Writing tests](#writing-tests)
- [Everyday commands](#everyday-commands)
- [Bigger projects](#bigger-projects)
- [Using cxpm with an existing CMake project](#using-cxpm-with-an-existing-cmake-project)
- [Leaving cxpm](#leaving-cxpm)
- [Troubleshooting](#troubleshooting)
- [Reference](#reference)
- [Contributing](#contributing)

---

## Install

### 1. Install cxpm

**Linux and macOS:**

```sh
curl -fsSL https://github.com/cxpm-dev/cxpm/raw/main/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/cxpm-dev/cxpm/raw/main/install.ps1 | iex
```

This puts `cxpm` in `~/.cxpm/bin` (`%USERPROFILE%\.cxpm\bin` on Windows) and
adds that folder to your `PATH`. Open a new terminal afterwards. Run the same
command again to update. At the end it runs `cxpm doctor`, which checks the
tools below and prints the command to install whatever is missing. Run
`cxpm doctor` yourself any time.

> These commands work once cxpm has a public release. Until then, build it from
> source: install Rust from [rustup.rs](https://rustup.rs), then run
> `cargo install --path crates/cli` in a copy of this repository.

### 2. Install the tools cxpm uses

cxpm runs these for you, so they need to be on your system:

| Tool | Why |
|---|---|
| a C++ compiler | compiles your code (`g++` or `clang++`) |
| `git`, `curl`, `tar` | download libraries (usually already installed) |
| `cmake` | builds libraries that use CMake (most of them) |
| `pkg-config` | tells cxpm how to link those libraries (optional) |
| `clang-format` | only for `cxpm fmt` |

You don't need to install `ninja` (the tool that runs the build): if it isn't on
your system, cxpm downloads its own copy the first time it builds.

**Linux (Debian/Ubuntu):**

```sh
sudo apt install build-essential cmake pkg-config git curl clang-format
```

**Linux (Arch):**

```sh
sudo pacman -S base-devel cmake pkgconf git curl clang
```

**macOS** (with [Homebrew](https://brew.sh)):

```sh
xcode-select --install        # the compiler
brew install cmake pkgconf clang-format
```

**Windows:** cxpm uses LLVM's `clang++` together with the Visual Studio C++
libraries. Install:

1. [Visual Studio](https://visualstudio.microsoft.com/) or its Build Tools, with
   the **"Desktop development with C++"** workload;
2. [LLVM](https://github.com/llvm/llvm-project/releases), recent enough for your
   Visual Studio (Visual Studio 2026 needs LLVM 22 or newer), and add its `bin`
   folder to `PATH`;
3. `cmake` and `git` (for example `winget install Kitware.CMake Git.Git`).

`curl` and `tar` come with Windows 10 and later. Microsoft's own compiler
(`cl.exe`) isn't supported yet.

---

## Your first project

```sh
cxpm init hello
cd hello
cxpm run
```

```
[1/2] CXX src/main.cpp
[2/2] LINK build/debug/hello
Hello from cxpm!
```

`cxpm init` made three files:

```
hello/
├── cxpm.toml        # describes your project (like package.json or Cargo.toml)
├── src/main.cpp     # your code
└── .gitignore
```

`cxpm.toml` is short, and every line says what it does:

```toml
[package]
name = "hello"
version = "0.1.0"
std = "c++20"         # C++ standard: c++17, c++20, c++23, ...

[build]
backend = "native"    # cxpm builds src/**/*.cpp itself (no CMake needed)
sanitize = true       # debug builds catch memory bugs (AddressSanitizer, UBSan)

# Libraries: `cxpm add fmt` writes them here. See `cxpm search`.
[dependencies]
```

Any `.cpp` file you add under `src/` is compiled automatically; there's no list
to keep up to date. The program ends up in `build/debug/hello`
(`build/release/hello` with `--release`).

### cxpm catches bugs for you

C++ lets you read past the end of an array or use memory after freeing it,
and usually the program just misbehaves later. In debug builds (the default
for `cxpm run` and `cxpm test`), cxpm turns on the compiler's
**sanitizers**: the moment such a bug happens, the program stops with a report
that names the file and line:

```
==33286==ERROR: AddressSanitizer: heap-use-after-free ...
    #0 in main src/main.cpp:7
```

They also catch undefined behavior (like signed integer overflow) and, on
Linux, memory leaks. Your own code is also compiled with warnings on
(`-Wall -Wextra`), so mistakes like unused variables show up early. Release
builds (`--release`) have no sanitizers and run at full speed. To turn the
sanitizers off, set `sanitize = false` in `cxpm.toml`. (Not with `--static`.
On Windows, cxpm copies the sanitizer's DLL next to your program so it runs
from anywhere.)

cxpm also writes `compile_commands.json` on every build, so editors with
clangd (VS Code, CLion, Neovim, ...) understand your code and its libraries
without any setup.

### Starting from a template

`cxpm init` can also give you a ready-made starting point:

```sh
cxpm init greeter --template cli     # a command-line tool (CLI11 + fmt)
cxpm init mylib --template lib       # a library with a header and tests (doctest)
```

| Template | What you get | Try |
|---|---|---|
| `app` (default) | `src/main.cpp` printing a greeting | `cxpm run` |
| `cli` | a tool with options and `--help`, using CLI11 and fmt | `cxpm run -- --help` |
| `lib` | `include/mylib/mylib.hpp`, `src/mylib.cpp`, a test in `tests/` | `cxpm test` |

The libraries a template uses are added to `cxpm.toml` like `cxpm add` would,
and downloaded on the first build. A `lib` project can be used from another
project with `cxpm add mylib --path ../mylib`.

---

## Run a single file

For a quick experiment you don't need a project at all:

```sh
cxpm run hello.cpp
cxpm run hello.cpp -- some arguments
```

Need a library? Name it in a comment at the top of the file, and cxpm fetches it:

```cpp
// cxpm: fmt
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

The comment takes registry packages (`fmt`, `fmt@11`) and the C++ standard
(`std=c++23`), separated by spaces: `// cxpm: fmt spdlog std=c++23`.
`#include "..."` of headers next to the file works as usual. cxpm builds in a
hidden folder (`~/.cxpm/scripts`), and running it again is instant if nothing
changed. The only file it writes next to yours is a `compile_commands.json`, so
your editor (clangd) knows the libraries and the C++ standard too; scripts in
one folder share it. cxpm never overwrites one that another tool made, and
writes none inside a project that already has one. When the file grows into a real
program, make a project with `cxpm init`.

---

## Adding libraries

```sh
cxpm add fmt
```

Now use it in `src/main.cpp`:

```cpp
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

```sh
cxpm run
```

The first time, cxpm downloads and builds the library, which takes a little
while. After that it's cached and shared by all your projects, so the next
build is instant and works offline.

### Which libraries can I add?

`cxpm search` lists the built-in registry:

| Name | What it is |
|---|---|
| `fmt` | string formatting (`fmt::print`) |
| `spdlog` | logging |
| `nlohmann-json` | JSON |
| `tomlplusplus` | TOML config files |
| `cli11` | command-line arguments |
| `magic-enum` | enum ↔ string |
| `glm` | math for graphics |
| `catch2`, `doctest`, `googletest` | testing frameworks |

You can ask for a version: `cxpm add fmt@11` or `cxpm add spdlog@^1.14`.
To remove a library: `cxpm remove fmt`.

### Libraries that aren't in the registry

Almost any library on GitHub (or anywhere else) works:

```sh
cxpm add mylib --git https://github.com/someone/mylib --tag v1.2.0
cxpm add zlib  --url https://example.com/zlib-1.3.1.tar.gz
cxpm add utils --path ../utils                 # a folder on your computer
```

A download link can be a `.tar.gz` / `.tar.xz` / `.tar.bz2` or a `.zip`.
cxpm prints a checksum the first time; add it with
`--sha256` (or in `cxpm.toml`) so the file can't change under you.

cxpm works out how to build it: libraries with a `CMakeLists.txt` are built
with CMake, other cxpm projects are built as part of yours, and anything else
is treated as header-only.

### The lockfile

`cxpm add` also writes `cxpm.lock`, which records the exact version and checksum
of every library. **Commit it**: anyone who builds your project gets exactly the
same code. To move to newer versions, run `cxpm update`.

---

## Writing tests

Add a test framework as a *dev-dependency* (used for your tests only):

```sh
cxpm add --dev doctest
```

Every file in `tests/` is its own test program. Create `tests/math.cpp`:

```cpp
#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include <doctest/doctest.h>

TEST_CASE("adding") {
    CHECK(1 + 1 == 2);
}
```

```sh
cxpm test             # build and run every test
cxpm test math        # only tests whose name contains "math"
cxpm test -v          # also show the output of passing tests
```

A test passes when its program exits with 0, so you don't need a framework at
all for simple checks. Output is only shown for tests that fail.

---

## Everyday commands

| You want to... | Run |
|---|---|
| build and run | `cxpm run` |
| run one file, no project | `cxpm run hello.cpp` |
| rebuild and rerun on every save | `cxpm run --watch` (also `cxpm test --watch`, `cxpm run hello.cpp --watch`) |
| pass arguments to your program | `cxpm run -- --my-flag value` |
| make an optimized build | `cxpm build --release` (or `cxpm run --release`) |
| run the tests | `cxpm test` |
| format all your code | `cxpm fmt` (`cxpm fmt --check` in CI) |
| add / remove a library | `cxpm add NAME`, `cxpm remove NAME` |
| find a library | `cxpm search json` |
| download everything after cloning a project | `cxpm install` |
| update libraries to newer versions | `cxpm update` |
| check your setup | `cxpm doctor` |
| see all options | `cxpm --help`, `cxpm add --help`, ... |

Messages from cxpm go to stderr, so `cxpm run > out.txt` captures only your
program's output.

**Watch mode.** `cxpm run --watch` builds and starts your program, then
rebuilds and restarts it every time you save a source file, header,
`cxpm.toml` or CMake file (a program that's still running is stopped first).
A compile error doesn't end it: fix the code, save, and it carries on.
`cxpm test --watch` reruns the tests the same way. Stop with Ctrl+C.

---

## Bigger projects

By default a project is one program built from `src/**/*.cpp`. When you want
a library plus programs that use it, list *targets* in `cxpm.toml`:

```toml
[targets.mathlib]
type = "lib"
sources = ["lib/**/*.cpp"]
include = ["lib/include"]      # headers other targets can #include

[targets.calc]
type = "bin"                   # sources default to src/**/*.cpp

[targets.unit]
type = "test"
sources = ["tests/unit/*.cpp"]
```

Every program and test links every library in the project, and every
library's headers are visible to all targets. Run a specific program with
`cxpm run calc`.

---

## Using cxpm with an existing CMake project

cxpm can drive a project that already has a `CMakeLists.txt`. Run `cxpm init`
in its folder:

```
$ cxpm init
Found a CMakeLists.txt in /home/you/myproject.
Use it to build this project? [Y/n]
```

Press Enter (or `y`) and cxpm writes a `cxpm.toml` with
`backend = "cmake"`, so it builds with your `CMakeLists.txt` and leaves your
files alone. Answer `n` to start a separate
native cxpm project instead. (Without a terminal, for example in a script,
the answer is yes.)

Then `cxpm add`, `cxpm build`, `cxpm run` and `cxpm test` (which runs `ctest`)
work as usual. Libraries you add are found with the normal `find_package(...)`
in your `CMakeLists.txt`; cxpm tells CMake where they are.

That includes libraries that aren't CMake projects themselves (cxpm libraries
and header-only folders): cxpm builds them and generates a CMake package for
each, with one target per library named `<package>::<library>`. Usually that's
just the package name twice:

```cmake
find_package(textlib REQUIRED)
target_link_libraries(myapp PRIVATE textlib::textlib)
```

---

## Leaving cxpm

You're never locked in:

```sh
cxpm export cmake
```

writes a normal `CMakeLists.txt` for your project and prints the `cmake` command
that builds it using the libraries cxpm already downloaded. Commit that file and
your project builds with plain CMake, with or without cxpm.

---

## Troubleshooting

**Start with `cxpm doctor`.** It checks your compiler (by building and running
a tiny program), the other tools, and the sanitizers, and prints one command
that installs whatever is missing on your system:

```
$ cxpm doctor
  ok      C++ compiler  c++ (GCC) 15.2.1 (`c++`; compiles and runs a test program)
  ok      sanitizers    work (debug builds catch memory bugs)
  ok      ninja         not installed; cxpm downloads ninja 1.13.2 on the first build
  WARN    cmake         not found (builds most libraries)
  ...
To install what's missing:
  sudo apt install cmake
```

**"`cmake` was not found on PATH"** (or `git`, `curl`, `clang-format`): install
that tool (see [Install](#install)) and open a new terminal.

**Typing `cxpm` runs something else.** On some Linux systems the libXpm package
installs an unrelated program also called `cxpm`. Make sure `~/.cxpm/bin` comes
first on your `PATH` (the install script does this; open a new terminal).

**A library fails to build.** cxpm shows the last lines of the library's build
log. Common causes: a missing system package the library needs, or a compiler
too old/new for that version. Try another version (`cxpm add fmt@11`) or pass a
CMake option: `cxpm add NAME --cmake-arg -DSOME_OPTION=OFF`.

**"no version of `X` satisfies every requirement"** Two libraries want incompatible versions of the
same thing. The message says who asked for what; change one of the versions
in `cxpm.toml`.

**My editor can't find headers.** Run `cxpm build` once; it writes
`compile_commands.json` at the project root, which clangd reads.

**Start fresh.** Delete the `build/` folder in your project. Downloaded and
built libraries live in `~/.cxpm` (`%USERPROFILE%\.cxpm` on Windows; or
`$CXPM_HOME`); deleting it is safe, cxpm downloads them again when needed.

**"AddressSanitizer" / "LeakSanitizer" / "runtime error" when running.**
That's a real bug the sanitizers found (see [cxpm catches bugs for
you](#cxpm-catches-bugs-for-you)); the report's first `#0 ... file.cpp:LINE`
line in your code is where it happened. "LeakSanitizer" means memory was
allocated and never freed. If you run the program under a debugger and the leak
checker complains it can't run there, set `ASAN_OPTIONS=detect_leaks=0`. To
turn sanitizers off for a project, set `sanitize = false` in `cxpm.toml`.

**Windows: errors inside Visual Studio's headers.** Your LLVM is probably older
than your Visual Studio. Update LLVM.

---

## Reference

### Commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N] [-t app/cli/lib]` | Create `cxpm.toml`, `src/main.cpp`, `.gitignore` (asks to use an existing `CMakeLists.txt`); `-t` picks a template |
| `cxpm build [--release] [--static] [--lto] [--backend B] [-- args]` | Build. Args after `--` go straight to the backend |
| `cxpm run [target] [build flags] [-w] [-- args]` | Build, then run a program. Args after `--` go to the program. `-w`/`--watch`: rebuild and restart on changes |
| `cxpm run file.cpp [build flags] [-w] [-- args]` | Build and run one file without a project (libraries from `// cxpm:` comments) |
| `cxpm test [filter] [-v] [-w] [-- args]` | Build and run the tests (`-w`: again on every change) |
| `cxpm fmt [--check]` | Format C++ files with clang-format |
| `cxpm export cmake [--force]` | Write a `CMakeLists.txt` for plain CMake |
| `cxpm add <pkg>... [--dev] [--git/--path/--url ...]` | Add libraries to `cxpm.toml` and install them |
| `cxpm remove <pkg>...` | Remove libraries (alias `rm`) |
| `cxpm search [term]` | List registry packages |
| `cxpm doctor` | Check the tools cxpm uses (and that the compiler really works); print the command to install what's missing |
| `cxpm install [build flags]` | Fetch and build libraries only, following `cxpm.lock` |
| `cxpm update [build flags]` | Like `install`, but pick the newest allowed versions and rewrite `cxpm.lock` |

### Dependencies in `cxpm.toml`

`cxpm add` writes these for you, but you can edit them by hand:

```toml
[dependencies]
fmt     = "12.2.1"                         # registry: means "^12.2.1"
json    = { version = "^3", cmake-args = ["-DJSON_Diagnostics=ON"] }
mylib   = { git = "https://github.com/me/mylib", tag = "v1.2" }   # or branch / rev
zlib    = { url = "https://example.com/zlib-1.3.1.tar.gz", sha256 = "..." }
local   = { path = "../local" }

[dev-dependencies]                         # only for your tests
doctest = "2"
```

- **Versions** follow Cargo/npm rules: `"11"` = `"^11"` = at least 11.0.0, below 12.
  cxpm picks the newest versions that satisfy everyone.
- **Where code comes from:** straight from each project's own releases or git
  repository, checked against a sha256 or commit. cxpm hosts no code.
- **The registry** is a set of recipes in [`registry/index/`](registry/index),
  built into cxpm. Set `CXPM_REGISTRY` to a folder of recipe files to use your own.
- **Cache:** sources and built libraries live in `~/.cxpm` (or `$CXPM_HOME`),
  shared by all projects.
- **How a library is built:** if it has a `cxpm.toml`, it's compiled inside your
  build with your flags; if it has a `CMakeLists.txt`, it's built once as a
  static library (optimized, with debug info) and linked using its pkg-config
  file when it has one; otherwise it's header-only (`include/` or its root).

### Build flags mean the same thing everywhere

| cxpm | native backend | cmake backend |
|---|---|---|
| `--release` | `-O2 -DNDEBUG` | `-DCMAKE_BUILD_TYPE=Release` |
| `--static` | `-static` | `-DBUILD_SHARED_LIBS=OFF` |
| `--lto` | `-flto` | `-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` |
| (debug build) | `-O0 -g`, plus `-fsanitize=address,undefined` unless `sanitize = false` | `-DCMAKE_BUILD_TYPE=Debug` (your CMakeLists.txt decides the rest) |

### Environment variables

| Variable | Effect |
|---|---|
| `CXX`, `CC` | compiler to use (default `c++`; `clang++` on Windows) |
| `CXPM_HOME` | where the cache lives (default `~/.cxpm`) |
| `CXPM_REGISTRY` | use this folder of recipes instead of the built-in registry |

cxpm uses the `ninja` on your `PATH`; without one, it downloads ninja
1.13.2 once into `~/.cxpm/tools` (checked by sha256) and uses that.

### Current limitations

- Only one version of each library per project (C++ can't link two).
- Registry recipes can only depend on other registry recipes.
- Windows: clang only, no `cl.exe` yet.
- No prebuilt binaries: each library is compiled once on your machine.

---

## Contributing

```sh
cargo test --workspace --no-fail-fast
```

- cxpm is a set of small Rust crates that never depend on each other; only
  `crates/cli` connects them:

  ```
  cxpm.toml ─► manifest ─► resolve ⇄ fetch ─► build ─► emit
                              ▲
                           registry
  ```

- Unit tests live next to the code; generated files are checked with
  [insta](https://insta.rs) snapshots (`cargo insta review`).
- End-to-end tests (`crates/cli/tests/`) build real projects against local git
  repos, tarballs and registries, with no network. They skip when a tool is missing;
  run with `CI=1` to make that a failure.
- `scripts/check-registry.sh` builds every registry library from upstream
  (needs the network). The manual "Registry check" GitHub workflow runs it on
  Linux, macOS and Windows.
- `scripts/check-templates.sh` creates and runs a project from every template
  (network; also part of the "Registry check" workflow).
- `scripts/check-install.sh` tests `install.sh` offline. The "Release" workflow
  builds cxpm for every platform and tests both install scripts; pushing a
  `v*` tag also publishes the release.
- The plan, decisions and status: [`docs/PLAN.md`](docs/PLAN.md).
  How to contribute: [CONTRIBUTING.md](CONTRIBUTING.md).

| Phase | Scope |
|---|---|
| 0 | Native builds, `init`/`build`/`run`, `compile_commands.json` ✅ |
| 1 | git + tarball dependencies, shared cache, CMake backend, lockfile ✅ |
| 2 | Registry with verified recipes, version solver, `add`/`remove`/`search` ✅ |
| 3 | Speed: parallel downloads, ~10 ms no-op builds ✅ |
| 4 | `cxpm test`, `cxpm fmt`, `cxpm export cmake`, dev-dependencies ✅ |
| 5 | Windows (clang + Visual Studio libraries), tested in CI ✅ |
| 6 | Easy setup: ninja downloaded on demand, install scripts, prebuilt releases ✅ |
| 7 | Bun-style workflow: `cxpm run file.cpp`, `--watch`, sanitizers + warnings by default ✅ |
| 8 | Templates: `cxpm init --template app/cli/lib` ✅ |
| 9 | `cxpm doctor`: check your setup, get the install command ✅ |

## Community

- Bluesky: [@cxpm.dev](https://bsky.app/profile/cxpm.dev)
- X: [@cxpmdev](https://x.com/cxpmdev)
- Email: hello@cxpm.dev

## License

[Apache License 2.0](LICENSE). Contributions are welcome from anyone, including
AI-assisted ones.

"cxpm" is the project's name, not a licensed asset: the license doesn't grant
the right to use it for forks or derived products (section 6).
