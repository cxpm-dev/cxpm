# Building your code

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

## Build flags mean the same thing everywhere

| cxpm | native backend | cmake backend |
|---|---|---|
| `--release` | `-O2 -DNDEBUG` | `-DCMAKE_BUILD_TYPE=Release` |
| `--static` | `-static` | `-DBUILD_SHARED_LIBS=OFF` |
| `--lto` | `-flto` | `-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` |
| (debug build) | `-O0 -g`, plus `-fsanitize=address,undefined` unless `sanitize = false` | `-DCMAKE_BUILD_TYPE=Debug` (your CMakeLists.txt decides the rest) |

Arguments after `--` in `cxpm build` go straight to the backend. On Windows the
link command reads its inputs from a response file, so libraries with hundreds
of parts (abseil) stay under the command-line length limit.

## Sanitizers and warnings

- On Linux, `cxpm run` and `cxpm test` give LeakSanitizer a suppressions file
  (unless `LSAN_OPTIONS` is set) for leaks inside system libraries a program
  can't fix: D-Bus (SDL), fontconfig, X11, Mesa/NVIDIA drivers, ALSA, PulseAudio.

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
- C files (yours, and a CMake project's through `CMAKE_C_FLAGS_INIT`) get
  `-fpermissive` with GCC, or `-Wno-error=` for each of `incompatible-pointer-types`,
  `int-conversion`, `implicit-function-declaration`, `implicit-int` and
  `return-mismatch` with clang: GCC 14 and clang 16 made these old-C patterns
  errors; they stay warnings.
- CMake-backend projects get none of this: your `CMakeLists.txt` decides.

## Windows: two toolchains

- cxpm asks the compiler what it builds for (`-dumpmachine`): `…-windows-msvc`
  means clang with the Visual Studio libraries, `…-mingw32` / `…-windows-gnu`
  means MinGW. Without `$CXX`, it uses `clang++`, unless `g++` is also installed and there is
  no Visual Studio (then clang could only build for MinGW if it targets it
  itself; LLVM is often installed just for clang-format). `clang-format` is
  also found in `C:\Program Files\LLVM\bin` when LLVM isn't on `PATH`.
- **clang + Visual Studio:** the DLL C runtime everywhere (`-fms-runtime-lib=dll`),
  `llvm-ar`, sanitizers as described above.
- **MinGW:** `ar` and the GNU linker; programs are linked with `-static`, so
  they don't need MinGW's DLLs (`libstdc++-6.dll`, `libgcc_s_seh-1.dll`,
  `libwinpthread-1.dll`) and run on other PCs. No sanitizers (MinGW's gcc ships
  none). With GCC 14 and newer, `libstdc++exp` is linked when present
  (`std::print`).

## Watch mode

`--watch` checks file times and sizes every 300 ms. It watches sources,
headers, `cxpm.toml`, `CMakeLists.txt` and `*.cmake` under the project,
skipping `build/`, `build-cmake/`, `target/` and hidden folders (for a single
file: only that file's folder). On a change it stops the running program,
rebuilds and starts it again; a failed build is reported and watching
continues. Sources of `path` dependencies aren't watched.

## Existing code (`cxpm init` without a build file)

- Sources: `src/**/*.{cpp,cc,cxx,c}` if `src/` has any; otherwise the files at
  the top (`*.cpp`) plus `<folder>/**/*.cpp` for other top-level folders,
  except `build`, `bin`, `obj`, `out`, `target`, `tests`, `test`, `examples`,
  `docs`, `include`, hidden folders and vendor folders.
- Vendor folders (`libs`, `lib`, `external`, `extern`, `third_party`,
  `3rdparty`, `vendor`, `deps`, `dependencies`), up to 4 levels deep: every
  `include` folder and every folder with headers becomes an include folder;
  library files this compiler links (`.a` for MinGW/Linux/macOS, `.lib` for
  clang with Visual Studio, also `.so`/`.dylib`) go into `link`. Of
  `libfoo.a` and `libfoo.dll.a`, only the static one; `foo-d` debug builds are
  left out when a release build is there.
- `link` entries with a folder or a library extension are files (relative to
  the project, linked by path); others are system libraries (`-l<name>`). They
  apply to every program and test. On Windows, after a build, `.dll` files from
  each linked file's folder and a `bin/` folder next to it are copied next to
  the programs (only when changed).
- Header folders inside vendor folders are dropped when no library files were
  found to link and every header the code takes from them belongs to a
  registry library (`external/include/SDL.h` from SDL's Windows download, on
  Linux): the registry's library is used instead.
- GLU and GLUT (`GL/glu.h`, `GL/glut.h`, `GL/freeglut.h`): cxpm asks the
  compiler whether it finds the header (`c++ -E` of an `#include`). If it does,
  the system's library is linked (`GLU`, `glut` + `GLU` on Linux); if not, the
  registry's `glu` / `freeglut`.

## Folders without cxpm.toml

`cxpm run`, `build`, `test` and `install` in a folder with code but no
`cxpm.toml` (and no `CMakeLists.txt`) use what `cxpm init` would write, without
writing it: the detected sources, include folders and `link`, plus registry
libraries for the `#include`s that aren't the project's own files.
[`registry/index/headers.txt`](https://github.com/cxpm-dev/cxpm/blob/main/registry/index/headers.txt)
maps includes to libraries (an exact header, or a folder like `fmt/`; the
longest match wins); it downloads with the recipes. The lockfile goes to
`build/cxpm.lock`, so the newest versions are used until `cxpm init` pins them.
A Makefile whose first target runs a program from its folder (`./main`
after compiling) isn't used: `cxpm build` would wait on the program.
ninja's own logs are kept in `build/<profile>/` too.
