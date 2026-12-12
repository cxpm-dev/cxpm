# CMake projects (`backend = "cmake"`)

- Without cxpm.toml, `cxpm run` uses `backend = "cmake"` and adds a registry
  library for each `find_package(<Name>)` in the project's CMakeLists.txt files
  (not `build/`, vendor folders or `QUIET` calls without `REQUIRED`): the
  recipe whose `cmake-package` is `<Name>` (exact, then ignoring case), or for
  libraries cxpm makes the package for, the recipe's name. CMake's own
  packages (Threads, OpenGL, PkgConfig...) are left to CMake; others are
  listed as "not in cxpm's registry". The lockfile goes to `build/cxpm.lock`.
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
