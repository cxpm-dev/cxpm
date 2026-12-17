# Use your existing code

Got a program that you build with something like `g++ *.cpp -o program`?
Just run it:

```sh
git clone https://github.com/someone/their-game
cd their-game
cxpm run
```

```
No cxpm.toml here: building *.cpp with raylib 6.2.0. `cxpm init` saves these settings.
```

cxpm builds the code it finds, and the libraries it uses come from its
`#include` lines: `#include "raylib.h"` gets raylib, `#include <fmt/core.h>`
gets fmt (see the [library list](library-list.md)). Nothing is written into
the folder except `build/`. To keep it out of git:

```sh
cxpm gitignore
```

```
Added to .gitignore: /build/ /build-cmake/ /compile_commands.json
```

Code written for an older version of a library gets that version: SFML 2
code (`window.pollEvent(event)`) gets SFML 2.6, not SFML 3. So does a
`CMakeLists.txt` with `find_package(SFML 2.6 ...)`.

C written for older compilers (`return 1;` in a `void` function, calling a
function before declaring it) builds with warnings instead of the errors
newer compilers give.

## Save the settings

To keep the settings (or change them), run `cxpm init` in the folder:

```sh
cd myprogram
cxpm init
cxpm run
```

```
Created `myprogram` in C:\Users\you\myprogram
  Found your code (see [targets] in cxpm.toml):
    sources  *.cpp
    include  include, libs/glfw/include
    link     libs/glfw/lib-mingw-w64/libglfw3.a
  cxpm run    build and run it
```

It also adds the libraries your `#include`s name to `[dependencies]`. Your
files stay where they are. cxpm finds:

| In your folder | cxpm uses it as |
|---|---|
| `.cpp` files at the top, or in `src/` | the code to build |
| `include/` (or `inc/`) | header folder (`-Iinclude`) |
| the folder an `#include "menus/Menu.h"` points into (`src/`, `Libraries/include`) | header folder |
| `libs/`, `lib/`, `external/`, ... with `include/` folders or headers | header folders |
| `.cpp` and `.c` files there (Dear ImGui, glad's `src/glad.c`) | built with your code |
| library files there (`.a` with MinGW, `.lib` with clang; `.a` or `.so` on Linux, `.a` or `.dylib` on macOS) | libraries to link |
| `.dll` files next to them (or in a `bin/` folder beside them) | copied next to your program |
| `.so` and `.dylib` files | found when your program starts, from any folder |

If the headers there belong to a library in the registry but no library file
works on your system (SDL's Windows download, on Linux), cxpm uses the
registry's library instead.

## Check what it found

It's all in `cxpm.toml`; edit the lists if something is missing:

```toml
[targets.myprogram]
type = "bin"
sources = ["*.cpp"]
include = ["include", "libs/glfw/include"]
link = ["libs/glfw/lib-mingw-w64/libglfw3.a", "opengl32", "gdi32"]
```

Examples, tests, Dear ImGui's `backends/` and libraries with their own
`CMakeLists.txt` aren't built. Add the files you use to `sources`:

```toml
sources = ["*.cpp", "libs/imgui/*.cpp",
           "libs/imgui/backends/imgui_impl_glfw.cpp",
           "libs/imgui/backends/imgui_impl_opengl3.cpp"]
```

## Several programs in one folder

If more than one file has a `main` (exercises, or a program and its variants),
each becomes its own program, built with the other source files:

```sh
cxpm run ex1
cxpm run ex2
```

## Files for one system

Files named for a system are only built there, so code with a Windows and a
Linux version of a file builds on both:

| File name ends with | Built on |
|---|---|
| `_windows`, `_win32` | Windows |
| `_linux` | Linux |
| `_macos`, `_darwin` | macOS |
| `_posix`, `_unix` | Linux and macOS |

## System libraries

cxpm adds the system libraries your `#include`s need: on Windows `winsock2.h`
needs `ws2_32` and `GL/gl.h` needs `opengl32`; on Linux `GL/gl.h` needs `GL`.
Each system's names are skipped on the others, so the same `cxpm.toml` works
everywhere.

GLU (`GL/glu.h`) and GLUT (`GL/glut.h`) need no setup: cxpm uses your
system's copy if it has one, and otherwise the registry's `glu` and `freeglut`.
To always use the registry's, add it:

```sh
cxpm add freeglut
```

On Linux, OpenGL's own headers come from the system's packages. If one is
missing, the build fails and cxpm says what to install, for example:

```
hint: this code uses GL/gl.h, which comes from your system, not a library cxpm downloads: sudo apt install libgl-dev
```

If linking still fails with `undefined reference to` a Windows or OpenGL function,
add the system library to `link`, the way you'd write `-l...`:

| You used to write | Put in `link` |
|---|---|
| `-lopengl32` | `"opengl32"` |
| `-lgdi32 -lwinmm` | `"gdi32", "winmm"` |
| `-lws2_32` (sockets) | `"ws2_32"` |
| `-lpthread` | `"pthread"` |

## Libraries from the registry instead

Many libraries you'd download by hand are one command away, and work on every
system without a `libs/` folder:

```sh
cxpm add glfw
cxpm add raylib
```

See the [library list](library-list.md).

## A CMake project

`cxpm run` works there too, using the `CMakeLists.txt`: see
[Existing CMake projects](cmake.md).

## Repos with their own build

If the repo comes with its own build, a `Makefile`, a `nob.c` or (on Linux and
macOS) a `build.sh`, `cxpm run` builds with it, then starts the program it made:

```sh
git clone https://github.com/someone/their-tool
cd their-tool
cxpm run
```

```
No cxpm.toml here: building with its Makefile.
```

If several programs come out, pick one: `cxpm run <name>`. If that build
fails (no `make` on Windows, a Linux-only Makefile), or the Makefile also
starts the program (`./main` after compiling), cxpm builds the code it finds
instead:

```
  its Makefile failed: building the sources directly instead.
```

## Other build systems

cxpm doesn't use Meson, autotools, Bazel or Visual Studio solutions. It says
so and prints the command to build with them instead:

```
error: this folder builds with Meson (meson.build), which cxpm can't use yet. Build it with that: meson setup build && meson compile -C build
```
