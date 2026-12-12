# CMake projects (`backend = "cmake"`)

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
