# Coming from other tools

cxpm does the whole job in one tool: it builds, runs, tests and adds
libraries, and you don't need a build file to get started.

| You use | What it does | With cxpm |
|---|---|---|
| **CMake** | Builds your code from a `CMakeLists.txt` you write | No build file to write. Your `CMakeLists.txt` keeps working, and `cxpm export cmake` writes one when you want plain CMake |
| **vcpkg / Conan** | Downloads and builds libraries. You still wire them into your build | `cxpm add fmt` and the library is fetched and linked. No toolchain files, no `find_package` |
| **xmake** | Builds and adds libraries, configured in `xmake.lua` | The same idea. cxpm builds code that has no build file at all and picks libraries from your `#include`s |
| **`g++ *.cpp`** | Fine until you need a library | Same one command, `cxpm run`, with libraries |

## Try it on code you already have

```sh
cd my-raylib-game     # main.cpp has #include "raylib.h"
cxpm run
```

```
No cxpm.toml here: building *.cpp with raylib 6.2.0. `cxpm init` saves these settings.
```

A project with a `CMakeLists.txt` works the same way: see
[Existing CMake projects](cmake.md).

## When another tool is the better fit

- **A library cxpm doesn't have**, like Qt or OpenCV: install it with your
  system's packages, vcpkg or Conan, and build with your own
  `CMakeLists.txt` ([Existing CMake projects](cmake.md)), whose
  `find_package` finds it.
- **A big existing build** with custom CMake logic: keep CMake. cxpm can still
  run it (`cxpm run` in the folder), but you won't gain much.
- **You want to leave later:** `cxpm export cmake`
  ([Switch to plain CMake](leave.md)).
