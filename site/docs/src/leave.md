# Switch to plain CMake

You're never locked in. One command turns your project into a normal CMake
project that builds without cxpm:

```sh
cxpm export cmake
```

```
  Wrote /home/you/hello/CMakeLists.txt
  Build it with plain CMake:
cmake -S . -B build-cmake -G Ninja -DCMAKE_PREFIX_PATH="/home/you/.cxpm/build/fmt-3a1ad76c9b7ea610/prefix"
  Libraries come from cxpm's folder (CMAKE_PREFIX_PATH). Without cxpm, install them another way (your system's packages, vcpkg) and leave it out.
```

Run the `cmake` command it prints, then build:

```sh
cmake -S . -B build-cmake -G Ninja -DCMAKE_PREFIX_PATH="..."
cmake --build build-cmake
./build-cmake/hello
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

The printed command uses the copies cxpm already built. To drop cxpm
completely, install the libraries another way (your system's package manager,
or vcpkg) and run `cmake` without `-DCMAKE_PREFIX_PATH`.

Libraries added with `--git` that cxpm doesn't know the CMake name of get a
`TODO` line in the file: add their `find_package` yourself.

## Already have a CMakeLists.txt?

Then `cxpm export cmake` stops and says so: use `--force` to overwrite it. If
your project already builds with CMake through cxpm, there's nothing to export;
see [Existing CMake projects](cmake.md).
