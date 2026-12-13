# Existing CMake projects

## Clone and run

```sh
git clone https://github.com/someone/their-tool
cd their-tool
cxpm run
```

```
No cxpm.toml here: building with CMakeLists.txt and sdl3 3.4.22, fmt 12.2.1. `cxpm init` saves these settings.
```

The libraries its `find_package(...)` lines ask for come from the
[library list](library-list.md). Others (Boost, Qt, ...) are listed so you can
install them yourself:

```
  Not in cxpm's registry (install them yourself if the build needs them): Boost
```

## Use cxpm with your CMakeLists.txt

```sh
cd myproject        # has a CMakeLists.txt
cxpm init           # answer Y: "Use it to build this project?"
cxpm add fmt
cxpm run
```

`cxpm init` also adds the libraries its `find_package` lines name. Your files
stay as they are. Use libraries the usual CMake way:

```cmake
find_package(fmt REQUIRED)
target_link_libraries(myapp PRIVATE fmt::fmt)
```

Libraries that aren't CMake projects work the same way, as `<name>::<name>`:

```cmake
find_package(stb REQUIRED)
target_link_libraries(myapp PRIVATE stb::stb)
```

`cxpm test` runs `ctest`.

## Switch to plain CMake

```sh
cxpm export cmake
```

This writes a `CMakeLists.txt` for your project and prints the `cmake` command
that builds it. You're never locked in: see [Switch to plain CMake](leave.md).
