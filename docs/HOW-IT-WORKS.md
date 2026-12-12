# How cxpm works

You don't need any of this to use cxpm; the [README](../README.md) covers
that. This page is for when you're curious, debugging something unusual, or
contributing.

## Building your code

- **Native backend** (the default for new projects): cxpm finds your sources
  (`src/**/*.cpp`, or the globs of each target), writes a `build.ninja` into
  `build/<debug|release>/` and runs ninja. A build where nothing changed takes
  about 10 ms.
- `.c` files are compiled as C with the C compiler (`$CC`, or the one that
  goes with the C++ compiler: `clang++` -> `clang`, `g++` -> `gcc`), with the
  same flags minus the C++ standard.
- Every program and test links every library in the project, and every
  library's `include` folders are visible to every target.
- **ninja:** cxpm uses the `ninja` on your `PATH`. Without one, it downloads
  the official ninja 1.13.2 release once into `~/.cxpm/tools`, checked by sha256.
- **`compile_commands.json`** is written at the project root on every build, so
  clangd and other editors see the exact flags.
- Messages from cxpm go to stderr, so `cxpm run > out.txt` captures only your
  program's output.

### Build flags mean the same thing everywhere

| cxpm | native backend | cmake backend |
|---|---|---|
| `--release` | `-O2 -DNDEBUG` | `-DCMAKE_BUILD_TYPE=Release` |
| `--static` | `-static` | `-DBUILD_SHARED_LIBS=OFF` |
| `--lto` | `-flto` | `-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` |
| (debug build) | `-O0 -g`, plus `-fsanitize=address,undefined` unless `sanitize = false` | `-DCMAKE_BUILD_TYPE=Debug` (your CMakeLists.txt decides the rest) |

Arguments after `--` in `cxpm build` go straight to the backend. On Windows the
link command reads its inputs from a response file, so libraries with hundreds
of parts (abseil) stay under the command-line length limit.

### Sanitizers and warnings

- Debug builds of native projects use AddressSanitizer and UBSan
  (`-fsanitize=address,undefined -fno-omit-frame-pointer`). Not with
  `--static`: the sanitizer runtimes can't be linked statically. On Linux,
  LeakSanitizer is on too, so a program that leaks exits with an error.
- Libraries built with CMake aren't instrumented; that's fine for these sanitizers.
- On Windows, cxpm turns off the container annotations of Microsoft's C++
  library (`_DISABLE_STL_ANNOTATION`; otherwise it refuses to link sanitized
  code with the libraries), links the DLL sanitizer runtime, and copies
  `clang_rt.asan_dynamic*.dll` next to your programs so they run from anywhere.
- Your own code (not libraries) is compiled with `-Wall -Wextra`.
- CMake-backend projects get none of this: your `CMakeLists.txt` decides.

### Windows: two toolchains

- cxpm asks the compiler what it builds for (`-dumpmachine`): `…-windows-msvc`
  means clang with the Visual Studio libraries, `…-mingw32` / `…-windows-gnu`
  means MinGW. Without `$CXX`, it uses `clang++` when installed, else `g++`.
- **clang + Visual Studio:** the DLL C runtime everywhere (`-fms-runtime-lib=dll`),
  `llvm-ar`, sanitizers as described above.
- **MinGW:** `ar` and the GNU linker; programs are linked with `-static`, so
  they don't need MinGW's DLLs (`libstdc++-6.dll`, `libgcc_s_seh-1.dll`,
  `libwinpthread-1.dll`) and run on other PCs. No sanitizers (MinGW's gcc ships
  none). With GCC 14 and newer, `libstdc++exp` is linked when present
  (`std::print`).

### Watch mode

`--watch` checks file times and sizes every 300 ms. It watches sources,
headers, `cxpm.toml`, `CMakeLists.txt` and `*.cmake` under the project,
skipping `build/`, `build-cmake/`, `target/` and hidden folders (for a single
file: only that file's folder). On a change it stops the running program,
rebuilds and starts it again; a failed build is reported and watching
continues. Sources of `path` dependencies aren't watched.

## Libraries

- **Where code comes from:** each project's own releases or git repository,
  checked against a sha256 or commit. cxpm hosts no code.
- **Downloads** can be tar archives (any format your `tar` reads) or `.zip`.
  cxpm unpacks zips itself; it refuses files that would land outside the
  package folder, and symbolic links.
- CMake libraries are built static (`BUILD_SHARED_LIBS=OFF`, and
  `ZLIB_USE_STATIC_LIBS=ON` so CMake's zlib finder looks for the static file).
- **Cache:** sources and built libraries live in `~/.cxpm` (or `$CXPM_HOME`),
  shared by all projects. Each exact version is downloaded and built once.
- **How a library is built:**
  - it has a `cxpm.toml`: compiled inside your build with your flags;
  - it has a `CMakeLists.txt`: built once as a static library (optimized, with
    debug info) and installed into the cache. For registry libraries, cxpm then
    asks CMake how to use it: it configures a tiny project that links the
    recipe's targets and reads the include folders, defines and link line from
    what CMake generated (cached next to the library). Other libraries are used
    through their pkg-config file, or else the files they installed;
  - its recipe lists `sources` (libraries with no usable build system, like
    sqlite's amalgamation or imgui): compiled inside your build, like a cxpm
    library;
  - otherwise it's header-only (its `include/` folder, or its root).
- Before building, cxpm checks the system libraries a recipe lists for Linux
  (`pkg-config --exists`) and, if some are missing, prints the command that
  installs them for your package manager (apt, dnf or pacman). It's only a
  warning: some libraries (SDL) build without them and leave features out.
- A recipe's `subdir` points into the download, for libraries whose
  `CMakeLists.txt` lives in a subfolder (`build/cmake`).
- **Versions** follow Cargo/npm rules: `"11"` = `"^11"` = at least 11.0.0,
  below 12. cxpm picks the newest versions that satisfy everyone, preferring
  the ones in `cxpm.lock`.
- **The registry** is a set of recipes in [`registry/index/`](../registry/index).
  Each one names an upstream download and its checksum. A recipe's
  dependencies can only be other registry recipes.
- **The registry updates itself.** cxpm has a built-in copy, and also
  downloads `registry/index/` from this repository (a shallow, sparse git
  checkout of only that folder, under 1 MB) into `$CXPM_HOME/index`. `cxpm add`,
  `cxpm search` and templates download it again when it's over an hour old;
  `cxpm update` always does; builds don't, unless a recipe the lockfile needs
  is missing (a lockfile from a newer list), then they download once and retry.
  The two copies are merged: the more recently changed one wins, and old
  versions only one copy has stay available, so old lockfiles keep working.
  Offline, or if the download fails, cxpm says so once and uses what it has.
  Recipes that use fields this cxpm doesn't know are skipped (the built-in
  copy, if any, is used; `cxpm add` says to update cxpm).
  `CXPM_INDEX_URL` points the download at another git repository (empty: never
  download); `CXPM_REGISTRY` replaces the registry with a folder of recipes.

## Existing CMake projects (`backend = "cmake"`)

- cxpm builds the libraries first, then configures your project with CMake
  (`-G Ninja`, the build type, the C++ standard) and puts every library's
  install folder on `CMAKE_PREFIX_PATH`, so `find_package` finds them.
- Libraries that aren't CMake projects (cxpm libraries, header-only folders)
  get a generated package in `build/<profile>/cxpm-deps/prefix/`: cxpm
  libraries are compiled by cxpm into static libraries, and each library
  becomes a `<package>::<library>` target. Packages of removed libraries are
  deleted, so `find_package` stops finding them.
- `cxpm export cmake` uses the same generated packages for those libraries, and
  prints a `cmake` command whose `CMAKE_PREFIX_PATH` includes them.
- `cxpm test` runs `ctest`.

## Single files (`cxpm run hello.cpp`)

- cxpm makes a hidden project for the file under
  `~/.cxpm/scripts/<name>-<hash of its path>/`, with its own lockfile and build
  folder. The file is compiled where it is, so `#include "x.h"` next to it works.
- The `// cxpm:` comment lines become that project's `[dependencies]` and `std`.
- For editors, cxpm writes a `compile_commands.json` next to the file, shared by
  the scripts in that folder. It never overwrites one another tool wrote, and
  writes none if the folder or a parent folder already has one (for example
  inside a project), because it would hide that one from the editor.

## `cxpm doctor`

It builds and runs a tiny program with your compiler, does the same with the
sanitizers on, and looks for the other tools. For whatever is missing it
prints one install command for your system's package manager (apt, dnf,
pacman, brew or winget).
