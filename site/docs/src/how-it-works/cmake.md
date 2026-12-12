# CMake projects (`backend = "cmake"`)

- Without cxpm.toml, `cxpm run` uses `backend = "cmake"` and adds a registry
  library for each `find_package(<Name>)` in the project's CMakeLists.txt files
  (not `build/`, vendor folders or `QUIET` calls without `REQUIRED`): the
  recipe whose `cmake-package` is `<Name>` (exact, then ignoring case), or for
  libraries cxpm makes the package for, the recipe's name. CMake's own
  packages (Threads, OpenGL, PkgConfig...) are left to CMake; others are
  listed as "not in cxpm's registry". The lockfile goes to `build/cxpm.lock`.
- **Every library on every link line.** For CMake projects, cxpm appends the
  link line of every library it provided to `CMAKE_C_STANDARD_LIBRARIES` and
  `CMAKE_CXX_STANDARD_LIBRARIES` (a script loaded after the first `project()`
  through `CMAKE_PROJECT_TOP_LEVEL_INCLUDES`). Old Find modules
  (`FindSDL2_ttf.cmake`, `FindASSIMP.cmake`) link only a library's own file,
  but a static library also needs what it uses (FreeType, zlib, `ws2_32`).
- **Old projects and CMake 4.** cxpm passes `CMAKE_POLICY_VERSION_MINIMUM=3.5`,
  so `cmake_minimum_required` below 3.5 works. Projects that set a policy CMake
  4 removed to OLD (`cmake_policy(SET CMP0042 OLD)`, as GLFW 3.0 does) can't
  build with CMake 4 at all: when cxpm finds that in a project's CMake files
  and the installed CMake is 4.x, it builds that project with CMake 3.31.12,
  downloaded once into `$CXPM_HOME/tools` (checked by sha256).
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
