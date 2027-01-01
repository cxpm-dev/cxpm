# Changelog

## Unreleased

### New

- The `CMakeLists.txt` from `cxpm export cmake` builds with a plain `cmake ..`,
  on computers without cxpm too: each library comes from the system, from
  cxpm's folder, or is downloaded.

### Fixed

- `bullet3` downloads again: its project removed this version from GitHub, so
  it now comes from another place, with the same checksum.
- Building `armadillo` no longer adds its build folder to CMake's list of
  packages in `~/.cmake`.

## 1.1.1 (2026-12-21)

### Fixed

- Adding a library no longer rebuilds others that have nothing to do with it.
  (Libraries that were affected are built one more time after updating.)
- Two builds that need the same library at the same time (an editor and a
  terminal, two projects) no longer break each other: the second waits.
- A download server that doesn't answer is given up on after about a minute
  instead of 11, and `glu`, `freetype` and `armadillo` are then downloaded
  from another place, with the same checksum.

## 1.1.0 (2026-12-17)

### New

- A failed build names the libraries the code `#include`s but the project
  doesn't have, with the command that adds them:
  `hint: src/main.cpp includes <nlohmann/json.hpp>, from the nlohmann-json library: cxpm add nlohmann-json`
  (for a single file: the `// cxpm:` line to add).
- Boost 1.93.0 in the registry: `cxpm add boost`, or `#include <boost/...>`
  with `cxpm run`. All of Boost's libraries except cobalt, mpi and python;
  the first build takes a few minutes. CMake projects with
  `find_package(Boost ...)` now build without installing Boost first.
- New docs page, [Use with an AI coding agent](https://cxpm.dev/docs/ai-agents.html),
  with instructions to paste into `AGENTS.md` or `CLAUDE.md`.
- `cxpm gitignore` creates `.gitignore`, or adds to it, the files cxpm
  generates: `build/`, `build-cmake/` and `compile_commands.json`.
  `cxpm init` now also adds them to a `.gitignore` the folder already has.
- New library: `giflib` (read and write GIF images).

### Fixed

- `cxpm export cmake` writes a `CMakeLists.txt` that configures again with
  packages like liblzma (1.0.0 failed with `if given arguments: ... Unknown arguments specified`).
- libsndfile builds the same on every machine: without FLAC, Vorbis, Opus and
  MP3 codecs, instead of picking up whichever the system has (and failing on
  a broken system FLAC).

## 1.0.0 (2026-12-14)

The first stable version: from now on, `cxpm.toml` and `cxpm.lock` stay
readable by every 1.x version ([stability](https://cxpm.dev/docs/stability.html)).

### New

- New docs page, [Switch to plain CMake](https://cxpm.dev/docs/leave.html),
  linked from the README, the site and the commands list. `cxpm export cmake`
  also says that libraries come from cxpm's folder and how to do without it.
- The registry check runs every week on every OS (macOS too): each library
  builds with cxpm, and its `cxpm export cmake` project with plain CMake.
- **Armadillo** (`cxpm add armadillo`: 15.8.0), for linear algebra, with LAPACK
  included: solvers and inverses work without installing anything.
- **OpenBLAS** (`cxpm add openblas`: 0.3.34): BLAS and LAPACK, no Fortran
  compiler needed.
- **GLU and GLUT need no setup:** code with `#include <GL/glu.h>` or
  `<GL/glut.h>` uses your system's copy if it has one, and otherwise the new
  `glu` (Mesa GLU 9.0.3) and `freeglut` (3.8.0) libraries.
- **SFML** (`cxpm add sfml`: SFML 3.1). Code written for SFML 2 gets SFML 2.6:
  a `find_package(SFML 2.6 ...)`, or SFML 2's event loop in code without a
  build file.

### Fixed

Found by building 30 beginner projects (raylib, SDL2, OpenGL, SFML) with no
setup, picked before trying any (`scripts/beginner-repos.txt`).

- Code without a build file: header folders are found where an
  `#include "menus/Menu.h"` points (`src/`, `Libraries/include`).
- Source files saved in a Windows code page (not UTF-8) were skipped when
  looking for the libraries they include.
- Linux: `GL/gl.h`, `GL/glu.h`, `GL/glut.h`, `GL/glew.h` get their system
  libraries linked, and when one isn't installed, the failed build says which
  package to install.
- Libraries whose installed CMake package names include folders it didn't
  install (SFML 3), or puts macOS frameworks in `lib/` (SFML 2), work.
- C written for older compilers (`return 1;` in a `void` function, mixed
  pointer types, calling undeclared functions) builds with warnings instead of
  the errors GCC 14 and clang 16 give, also in a project's own CMake build.
- A repo's copy of a library's headers without a library file for your system
  (SDL's Windows download, on Linux) no longer hides the registry's library.
- A Makefile that also starts the program (`./main` after compiling) no longer
  keeps the build waiting: cxpm builds the code directly.
- SDL2 programs with `int main()` build on Windows (SDL no longer renames
  `main` there, and SDL2main isn't linked).
- GLM 1.0's experimental headers (`glm/gtx/...`) work, as in GLM 0.9.
- CMake packages that use another package without loading it (freeglut's
  `OpenGL::GL`) work, with cxpm and in `cxpm export cmake`.
- `cxpm export cmake` also finds the libraries cxpm compiles itself that a
  dependency needs (GLU, for freeglut).
- Code using GLEW's header gets GLU too (the header includes `GL/glu.h`).

## 0.9.6 (2026-12-13)

### New

- **F5 debugging in VS Code:** after a build in VS Code's terminal, cxpm writes
  `.vscode/launch.json` and `tasks.json`, so F5 builds and stops at your
  breakpoints (gdb with MinGW and on Linux, lldb on macOS, Visual Studio's
  debugger with clang on Windows).

### Fixed

- Windows with clang: debug builds write a `.pdb`, so debuggers find the code.
- `cxpm doctor` (also run by the installer) no longer puts optional tools such as
  clang-format into the install command for what's missing. They get their own
  line, marked optional.

## 0.9.5 (2026-12-12)

Found by building 24 real GitHub repos with no setup (`scripts/check-repos.sh`).

### Fixed

- CMake projects declaring an old `cmake_minimum_required` (below 3.5) build
  with CMake 4, like libraries already did.
- Windows: system libraries are added from `#include`s (`winsock2.h` gets
  `ws2_32`); Windows-only names in `link` are skipped elsewhere.
- Windows with clang and macOS: code using what C++20 removed (`std::result_of`) builds,
  as it does with MinGW and on Linux.

### New

- **SDL2 and its add-ons** (`sdl2`, `sdl2-image`, `sdl2-mixer`, `sdl2-ttf`,
  `sdl2-net`), **FreeType** and **Assimp** in the registry: what most game and
  OpenGL tutorials use.
- Source files named `*_windows`, `*_linux`, `*_macos`, `*_posix` are only
  built on that system.
- Debug builds on Linux don't report leaks inside system libraries (SDL's
  D-Bus, graphics drivers) as the program's.
- `#include <SDL2/SDL_mixer.h>` works as well as `"SDL_mixer.h"`: a library's
  `include/` folder is always visible (also in `cxpm export cmake`).
- `cxpm export cmake` also links the libraries a dependency needs, for packages
  that lose them when installed static (SDL2_ttf).
- **Repos with their own build:** with no cxpm.toml or CMakeLists.txt, `cxpm run`
  uses the repo's `Makefile`, `nob.c` or `build.sh` and starts the program it
  made. If that build fails, cxpm builds the sources it finds, as before.
- CMake projects whose own Find modules link only a library's main file (most
  SDL2 and OpenGL tutorials) link its dependencies too; on Windows also the
  system libraries their `#include`s need.
- Windows with clang: code asking for C++11 gets C++14 (Microsoft's C++
  library needs it), as it builds with MinGW.
- Projects asking for CMake behavior CMake 4 removed (old GLFW copies in
  OpenGL tutorials) build with CMake 3.31, downloaded once.
- A failed build points out an `#include` whose upper/lower case doesn't match
  the file (Linux), and POSIX-only headers on Windows (use WSL).

## 0.9.4 (2026-12-12)

### New

- **Run a repo without setup:** `cxpm run` in a folder with code but no
  `cxpm.toml` builds it, and adds the registry libraries its `#include`s name
  (`raylib.h` gets raylib). `cxpm init` adds them too.
- **CMake repos too:** with a `CMakeLists.txt` and no `cxpm.toml`, `cxpm run`
  builds with it and fetches the registry libraries its `find_package` lines
  name; others (Boost, Qt) are listed to install yourself.
- A folder where several files have a `main` (exercises) builds one program
  per file: `cxpm run ex1`.
- Folders that build with Meson, autotools, Bazel, a Makefile or a Visual
  Studio solution get a clear message with the command to use instead.

### Fixed

- `cxpm init` in a folder whose name has spaces works (`My Game` becomes
  `My-Game`).
- ninja's logs (`.ninja_log`, `.ninja_deps`) stay in `build/` instead of the
  project folder.
- angelscript and blake3 are really built (they were treated as header-only).
- entt, pegtl, rapidjson and utfcpp have their right CMake package names.

## 0.9.3 (2026-12-12)

Found by testing on Windows (MinGW) and Linux as new users.

### New

- `cxpm init` on existing code also builds library sources kept in `libs/`
  (Dear ImGui, glad's `glad.c`), skipping examples, ImGui's `backends/` and
  libraries with their own build file.
- New projects use `include/` for headers without any setting.
- Tests in `tests/` find the program's header folders.

### Fixed

- Prebuilt `.so`/`.dylib` libraries in `libs/` are found when the program
  starts (Linux, macOS).
- `cxpm add` of CMake libraries works with GCC 14 + CMake 3.28 (no C++20
  module scanning for dependencies).
- MinGW: editors with clangd see MinGW's headers (no false errors).
- CMake projects: no warning about settings cxpm passes for libraries.

## 0.9.2 (2026-12-12)

### New

- **Existing code without a build file:** `cxpm init` in its folder finds the
  sources (`*.cpp` at the top or in `src/`), `include/` folders and prebuilt
  libraries in `libs/`, and writes them into `cxpm.toml`. Then `cxpm run`.
- **`link = [...]`** in `[targets.<name>]`: prebuilt library files in the
  project and system libraries (`opengl32`). On Windows, their DLLs are
  copied next to your programs. `cxpm export cmake` keeps them.

### Fixed

- macOS: libraries that use the system's zlib (ixwebsocket) build again, and
  mimalloc no longer crashes debug builds. All 121 registry libraries are now
  checked on macOS too (curl and cpr still need HTTPS support there).

### Changed

- `cxpm doctor` marks tools only one feature needs as `optional` (like
  clang-format, for `cxpm fmt`) and says cxpm works without them.

## 0.9.1 (2026-12-12)

### Fixed

- Windows with MinGW: `cxpm doctor` no longer tells you to install LLVM for
  clang-format; it gives the MSYS2 command instead. cxpm also keeps using
  MinGW's gcc when LLVM is installed without Visual Studio, and finds
  `clang-format` in LLVM's folder when LLVM isn't on `PATH`.

## 0.9.0 (2026-12-12): public beta

Everything since 0.2.0.

### New

- **Docs at [cxpm.dev/docs](https://cxpm.dev/docs/)**: a page with examples
  for every task, the full library list, and a separate "How it works" section.

- **Windows with MinGW (gcc)**, next to LLVM clang + Visual Studio. cxpm picks
  clang when it's installed, otherwise gcc (`CXX=g++` to choose). Programs built
  with MinGW run on other PCs without MinGW's DLLs.
- **121 libraries in the registry** (from 10), each checked on Linux (gcc and
  clang) and Windows (clang and MinGW): SDL3, GLFW, raylib, imgui, sqlite, curl
  and cpr (HTTPS), Eigen, abseil, bullet3, flatbuffers, zstd and many more.
- **CMake projects can use any dependency**, including cxpm libraries and
  header-only folders (`find_package(name CONFIG REQUIRED)`).
- **Downloads can be `.zip`** as well as tar archives.
- **Single files work in your editor**: `cxpm run hello.cpp` writes a
  `compile_commands.json` next to the file.
- **Sanitizers on Windows** (clang): debug builds catch memory bugs there too.
- **C files** (`.c`) in targets are compiled as C.
- **The registry updates itself**: new and fixed recipes arrive without a new
  cxpm (downloaded from the cxpm repository at most once an hour; offline, the
  last copy or the built-in one is used).
- **`--json`** for `cxpm search` and `cxpm doctor`.
- **Progress while dependencies build** (in a terminal).
- **`cxpm doctor`** knows MinGW, explains old-compiler and PATH problems, and
  checks sanitizers on Windows.

### Changed

- Libraries from the registry are used the way their own CMake package says
  (include folders, defines, link libraries), which fixes several libraries on
  Windows.
- `cxpm export cmake` uses generated packages for cxpm libraries and
  header-only dependencies instead of leaving a TODO.
- Downloads retry server errors a few times before failing.

### Fixed

- The installer also sets `PATH` for bash login shells, and points out another
  `cxpm` (libXpm's image tool) when it's on `PATH`.

### Known limitations

- HTTPS libraries (curl, cpr) don't build on macOS yet.
- Some registry libraries don't build with one Windows toolchain; cxpm says
  which and why.
- Microsoft's `cl.exe` isn't supported.
