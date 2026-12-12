# Add a library

```sh
cxpm add fmt
```

```cpp
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

```sh
cxpm run
```

That's it: no download, include path or link setting. The first build compiles
the library; after that it's reused by all your projects, also offline.

## Find a library

```sh
cxpm search json
```

```
cereal         1.3.2      a header-only C++11 serialization library ...
cjson          1.7.19     Ultralightweight JSON parser in ANSI C
...
```

Or browse the [library list](library-list.md).

## A specific version

```sh
cxpm add fmt@11          # newest 11.x
cxpm add spdlog@^1.14    # 1.14 or newer, below 2
```

## Remove one

```sh
cxpm remove fmt
```

## Any other library

Most libraries on GitHub work, even if they aren't in the list:

```sh
cxpm add mylib --git https://github.com/someone/mylib --tag v1.2.0
cxpm add zlib  --url https://example.com/zlib-1.3.1.tar.gz    # or a .zip
cxpm add utils --path ../utils                                 # a folder on your computer
```

For `--url`, cxpm prints a checksum the first time; add it with `--sha256`.

## Library options

Turn a library's CMake option on or off:

```sh
cxpm add sdl3 --cmake-arg -DSDL_TESTS=OFF
```

## Share the exact versions

Commit `cxpm.lock`. It pins every library's exact version, so everyone who
clones the project builds the same code:

```sh
git clone https://github.com/you/project
cd project
cxpm install      # download and build what cxpm.lock lists
```

Move to newer versions:

```sh
cxpm update
```

## Libraries only your tests use

```sh
cxpm add --dev doctest
```
