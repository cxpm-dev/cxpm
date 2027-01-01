# Switch to plain CMake

You're never locked in. One command turns your project into a normal CMake
project that builds without cxpm:

```sh
cxpm export cmake
```

Then build it like any CMake project:

```sh
mkdir build-cmake && cd build-cmake
cmake ..
cmake --build .
./hello
```

## What you get

A `CMakeLists.txt` with everything from `cxpm.toml`: your programs and
libraries, the C++ standard, and your tests (`ctest` runs them). Libraries are
found the usual CMake way:

```cmake
find_package(fmt REQUIRED)
target_link_libraries(hello PRIVATE fmt::fmt)
```

## Your libraries

Nobody needs cxpm to build it. `cmake ..` looks for each library in this order:

1. installed on the system, in the version you use or a newer compatible one
2. already built by cxpm on this computer
3. downloaded and built in the build folder (only the first time)

It says which one it used:

```
-- fmt: using this system's
-- raylib: downloading 6.2.0
-- raylib: building
```

Libraries you added with `--git`, `--url` or `--path` are only in cxpm's
folder: `cxpm export cmake` then prints the `cmake` command to use. Those that
cxpm doesn't know the CMake name of get a `TODO` line in the file: add their
`find_package` yourself.

On another operating system, run `cxpm export cmake --force` there if a library
is missing: a few need other libraries on each system.

## Already have a CMakeLists.txt?

Then `cxpm export cmake` stops and says so: use `--force` to overwrite it. If
your project already builds with CMake through cxpm, there's nothing to export;
see [Existing CMake projects](cmake.md).
