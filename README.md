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

> **Status: public beta (0.9).** It works on Linux, macOS and Windows and is
> tested on all three, but it's young: [try it](docs/TRY-IT.md) and tell us
> what breaks. The registry has 121 popular libraries
> (listed [below](#add-a-library)), new ones arrive without updating cxpm, and
> you can add almost any other library straight from git or a download link.

---

## Contents

- [Install](#install)
- [Your first project](#your-first-project)
- [Run a single file](#run-a-single-file)
- [Add a library](#add-a-library)
- [Write tests](#write-tests)
- [Everyday commands](#everyday-commands)
- [A library and programs in one project](#a-library-and-programs-in-one-project)
- [Use it with an existing CMake project](#use-it-with-an-existing-cmake-project)
- [Switch to plain CMake](#switch-to-plain-cmake)
- [Troubleshooting](#troubleshooting)
- [Reference](#reference)

---

## Install

**Linux and macOS:**

```sh
curl -fsSL https://github.com/cxpm-dev/cxpm/raw/main/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/cxpm-dev/cxpm/raw/main/install.ps1 | iex
```

Open a new terminal afterwards. Run the same command again to update.

> These commands work once cxpm has a public release. Until then, build it from
> source: install Rust from [rustup.rs](https://rustup.rs), then run
> `cargo install --path crates/cli` in a copy of this repository.

The installer ends by running `cxpm doctor`, which checks your compiler and
tools and prints the one command that installs whatever is missing. Or
install them yourself:

**Debian/Ubuntu:**

```sh
sudo apt install build-essential cmake pkg-config git curl clang-format
```

**Arch:**

```sh
sudo pacman -S base-devel cmake pkgconf git curl clang
```

**macOS** (with [Homebrew](https://brew.sh)):

```sh
xcode-select --install
brew install cmake pkgconf clang-format
```

**Windows**, either of these:

- **MinGW (gcc)**, what many courses use. Already have it (`g++ --version`
  works in a terminal)? Then you only need `winget install Kitware.CMake Git.Git`.
  Otherwise install [MSYS2](https://www.msys2.org), and in its "MSYS2 UCRT64"
  terminal run:

  ```sh
  pacman -S mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-cmake mingw-w64-ucrt-x86_64-ninja mingw-w64-ucrt-x86_64-pkgconf
  ```

  then add `C:\msys64\ucrt64\bin` to your `PATH` and `winget install Git.Git`. Programs you build run on
  other PCs too, without MinGW installed.

- **LLVM + Visual Studio**:
  1. [Visual Studio](https://visualstudio.microsoft.com/) or its Build Tools, with
     the **"Desktop development with C++"** workload;
  2. [LLVM](https://github.com/llvm/llvm-project/releases), with its `bin` folder
     on `PATH` (Visual Studio 2026 needs LLVM 22 or newer);
  3. `winget install Kitware.CMake Git.Git`

cxpm uses clang when it's installed, otherwise gcc. To pick MinGW when you
have both, set `CXX=g++`.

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

Write your code in `src/`; every `.cpp` file there is built, no list to
maintain. Settings live in `cxpm.toml`, and each line in it says what it does.

Debug builds (the default) stop at memory bugs and undefined behavior, and
tell you the file and line:

```
==33286==ERROR: AddressSanitizer: heap-use-after-free ...
    #0 in main src/main.cpp:7
```

`cxpm run --release` builds without these checks, at full speed. (MinGW on
Windows doesn't have them; debug builds there still warn about mistakes.) Editors
with clangd (VS Code, CLion, Neovim, ...) work with no setup.

### Start from a template

```sh
cxpm init greeter --template cli     # a command-line tool (CLI11 + fmt)
cxpm init mylib --template lib       # a library with a header and tests (doctest)
```

| Template | What you get | Try |
|---|---|---|
| `app` (default) | `src/main.cpp` printing a greeting | `cxpm run` |
| `cli` | a tool with options and `--help`, using CLI11 and fmt | `cxpm run -- --help` |
| `lib` | `include/mylib/mylib.hpp`, `src/mylib.cpp`, a test in `tests/` | `cxpm test` |

Use a `lib` project from another project with `cxpm add mylib --path ../mylib`.

---

## Run a single file

No project needed:

```sh
cxpm run hello.cpp
cxpm run hello.cpp -- some arguments
```

Need a library? Name it in a comment, and cxpm fetches it:

```cpp
// cxpm: fmt
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

More than one, or a C++ standard: `// cxpm: fmt spdlog std=c++23` (a version: `fmt@11`).
Your editor picks up the libraries too. When the file grows into a real
program, make a project with `cxpm init`.

---

## Add a library

```sh
cxpm add fmt
```

```cpp
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

```sh
cxpm run
```

The first build downloads and compiles the library; after that it's cached
for all your projects and works offline.

**In the registry** (`cxpm search`):

| For | Libraries |
|---|---|
| text and logging | `fmt`, `spdlog`, `quill`, `plog`, `glog`, `loguru`, `termcolor`, `tabulate`, `indicators` |
| data formats | `nlohmann-json`, `simdjson`, `rapidjson`, `jsoncpp`, `cjson`, `yyjson`, `jansson`, `yaml-cpp`, `libyaml`, `tomlplusplus`, `toml11`, `pugixml`, `tinyxml2`, `libxml2`, `flatbuffers`, `cereal`, `bitsery` |
| command-line tools | `cli11`, `cxxopts`, `argparse`, `argh`, `docopt`, `ftxui` |
| compression and archives | `zlib`, `zlib-ng`, `zstd`, `lz4`, `liblzma`, `libdeflate`, `libzip`, `minizip-ng` |
| storage | `sqlite3`, `sqlitecpp`, `hiredis`, `leveldb` |
| networking and TLS | `curl`, `cpr`, `cpp-httplib`, `asio`, `libuv`, `ixwebsocket`, `zeromq`, `cppzmq`, `nng`, `mbedtls` |
| audio | `opus`, `libsndfile` |
| games and graphics | `sdl3`, `glfw`, `raylib`, `imgui`, `stb`, `glm`, `cglm`, `nanosvg`, `box2d`, `bullet3`, `reactphysics3d`, `recastnavigation`, `meshoptimizer`, `draco`, `entt`, `flecs` |
| scripting | `sol2`, `angelscript` |
| math and speed | `eigen`, `taskflow`, `tbb`, `concurrencpp`, `highway`, `xsimd`, `simdutf`, `xtensor`, `xtl`, `nlopt`, `xxhash`, `blake3`, `crc32c`, `mimalloc`, `concurrentqueue`, `readerwriterqueue`, `robin-map`, `unordered-dense`, `tsl-ordered-map`, `frozen` |
| text processing | `re2`, `ctre`, `oniguruma`, `pegtl`, `utfcpp`, `utf8proc`, `double-conversion`, `fast-float`, `inja` |
| general utilities | `abseil`, `range-v3`, `tl-expected`, `expected-lite`, `optional-lite`, `span-lite`, `gsl-lite`, `ms-gsl`, `function2`, `magic-enum`, `nameof`, `stduuid` |
| testing and benchmarks | `catch2`, `doctest`, `googletest`, `trompeloeil`, `fakeit`, `benchmark` |

A specific version: `cxpm add fmt@11`, `cxpm add spdlog@^1.14`. Remove one:
`cxpm remove fmt`.

**Anything else** (most libraries on GitHub work):

```sh
cxpm add mylib --git https://github.com/someone/mylib --tag v1.2.0
cxpm add zlib  --url https://example.com/zlib-1.3.1.tar.gz    # or a .zip
cxpm add utils --path ../utils                                 # a folder on your computer
```

For a `--url`, cxpm prints a checksum the first time; add it with `--sha256`.

**Commit `cxpm.lock`.** It pins the exact version of every library, so
everyone gets the same code. `cxpm update` moves to newer versions.

---

## Write tests

```sh
cxpm add --dev doctest
```

Each file in `tests/` is a test program. `tests/math.cpp`:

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

A test passes when its program exits with 0, so simple checks need no framework.

---

## Everyday commands

| You want to... | Run |
|---|---|
| build and run | `cxpm run` |
| run one file, no project | `cxpm run hello.cpp` |
| rebuild and rerun on every save | `cxpm run --watch` (also `cxpm test --watch`) |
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

---

## A library and programs in one project

List *targets* in `cxpm.toml`:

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

Programs and tests link the libraries automatically. Run one program with
`cxpm run calc`.

---

## Use it with an existing CMake project

```sh
cd myproject        # has a CMakeLists.txt
cxpm init           # answer Y: "Use it to build this project?"
cxpm add fmt
cxpm run
```

Your files stay as they are. Use libraries the usual CMake way:

```cmake
find_package(fmt REQUIRED)
target_link_libraries(myapp PRIVATE fmt::fmt)
```

Libraries that aren't CMake projects work the same way, as
`<name>::<name>`. `cxpm test` runs `ctest`.

---

## Switch to plain CMake

```sh
cxpm export cmake
```

writes a `CMakeLists.txt` for your project and prints the `cmake` command that
builds it. You're never locked in.

---

## Troubleshooting

**Run `cxpm doctor` first.** It checks everything and prints the command to
install what's missing:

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
it (see [Install](#install)) and open a new terminal.

**"Xpm Error: Cannot open file." (or `cxpm` does something else).** That's a
different program with the same name, from libXpm, found first on your `PATH`.
Open a new terminal; if it still happens, run
`export PATH="$HOME/.cxpm/bin:$PATH"` and add that line to your shell's startup
file.

**"needs system libraries that seem to be missing".** Some libraries (SDL,
GLFW, raylib on Linux) need your system's window and graphics libraries. Run
the install command cxpm prints, then build again.

**A library fails to build.** Try another version (`cxpm add fmt@11`), or turn
off the part that fails: `cxpm add NAME --cmake-arg -DSOME_OPTION=OFF`.

**"no version of `X` satisfies every requirement".** Two libraries want
incompatible versions of `X`; the message says who wants what. Change one of
them in `cxpm.toml`.

**"AddressSanitizer" / "runtime error" when running.** A real bug in your
program: the first `#0 ... file.cpp:LINE` line in your code is where it
happened. "LeakSanitizer" means memory was never freed. Under a debugger, set
`ASAN_OPTIONS=detect_leaks=0`. To turn the checks off, set `sanitize = false`
in `cxpm.toml`.

**My editor can't find headers.** Run `cxpm build` once.

**Windows: errors inside Visual Studio's headers.** Update LLVM.

**"unrecognized command-line option '-std=c++20'".** Your compiler is older
than C++20 (old MinGW versions are). Update it, or set `std = "c++17"` in
`cxpm.toml`.

**Start fresh.** Delete `build/` in your project. To clear downloaded
libraries too, delete `~/.cxpm` (`%USERPROFILE%\.cxpm`); cxpm downloads them
again when needed.

---

## Reference

### Commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N] [-t app/cli/lib]` | Create a project; `-t` picks a template |
| `cxpm build [--release] [--static] [--lto] [-- args]` | Build. Args after `--` go to the backend |
| `cxpm run [target] [build flags] [-w] [-- args]` | Build and run a program. `-w`/`--watch`: again on every save |
| `cxpm run file.cpp [build flags] [-w] [-- args]` | Build and run one file, no project |
| `cxpm test [filter] [-v] [-w] [-- args]` | Build and run the tests |
| `cxpm fmt [--check]` | Format C++ files with clang-format |
| `cxpm export cmake [--force]` | Write a `CMakeLists.txt` for plain CMake |
| `cxpm add <pkg>... [--dev] [--git/--path/--url ...]` | Add libraries |
| `cxpm remove <pkg>...` | Remove libraries (alias `rm`) |
| `cxpm search [term] [--json]` | List registry libraries (`--json` for scripts) |
| `cxpm doctor [--json]` | Check your setup; print the command to install what's missing |
| `cxpm install` | Download and build libraries, following `cxpm.lock` |
| `cxpm update` | Move libraries to the newest allowed versions |

### Libraries in `cxpm.toml`

`cxpm add` writes these; you can also edit them by hand:

```toml
[dependencies]
fmt     = "12.2.1"                         # at least 12.2.1, below 13
json    = { version = "^3", cmake-args = ["-DJSON_Diagnostics=ON"] }
mylib   = { git = "https://github.com/me/mylib", tag = "v1.2" }   # or branch / rev
zlib    = { url = "https://example.com/zlib-1.3.1.tar.gz", sha256 = "..." }
local   = { path = "../local" }

[dev-dependencies]                         # only for your tests
doctest = "2"
```

### Stability

From version 1.0, `cxpm.toml` and `cxpm.lock` stay readable by every later
1.x version: new settings are only ever added, never renamed or removed. If a
2.0 ever changes them, cxpm will tell you what to change.

### Environment variables

| Variable | Effect |
|---|---|
| `CXX`, `CC` | compiler to use (default `c++`; `clang++` on Windows) |
| `CXPM_HOME` | where downloaded libraries are kept (default `~/.cxpm`) |
| `CXPM_REGISTRY` | use this folder of recipes instead of the registry |
| `CXPM_INDEX_URL` | git repository to download the registry from; empty = never download |

### Limitations

- One version of each library per project (C++ can't link two).
- Windows: clang or MinGW's gcc, not Microsoft's `cl.exe` yet.
- Libraries are compiled on your machine (once), not downloaded prebuilt.

---

## More

- [Trying cxpm](docs/TRY-IT.md): a 15-minute test run, and how to report
  problems.
- [How cxpm works](docs/HOW-IT-WORKS.md): what it does behind each command.
- [Contributing](CONTRIBUTING.md): building cxpm, tests, adding a library to
  the registry. Plan and status: [`docs/PLAN.md`](docs/PLAN.md).
- Bluesky [@cxpm.dev](https://bsky.app/profile/cxpm.dev) · X
  [@cxpmdev](https://x.com/cxpmdev) · hello@cxpm.dev

## License

[Apache License 2.0](LICENSE). Contributions are welcome from anyone, including
AI-assisted ones.

"cxpm" is the project's name, not a licensed asset: the license doesn't grant
the right to use it for forks or derived products (section 6).
