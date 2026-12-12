# Existing CMake projects

## Use cxpm with your CMakeLists.txt

```sh
cd myproject        # has a CMakeLists.txt
cxpm init           # answer Y: "Use it to build this project?"
cxpm add fmt
cxpm run
```

Your files stay as they are. Use libraries the usual CMake way:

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
that builds it. You're never locked in.
