# Your first project

```sh
cxpm init hello
cd hello
cxpm run
```

```
[1/2] CXX src/main.cpp
[2/2] LINK build/debug/hello
Hello from cxpm!
```

Your code goes in `src/`. Every `.cpp` file there is built; there's no list to
keep up to date. Headers go next to them or in `include/`:

```
hello/
  cxpm.toml        settings
  include/util.h
  src/main.cpp     #include "util.h"
  src/util.cpp
```

## Debug and release

```sh
cxpm run             # debug build: stops at memory bugs
cxpm run --release   # optimized, full speed
```

A debug build tells you where a memory bug happened:

```
==33286==ERROR: AddressSanitizer: heap-use-after-free ...
    #0 in main src/main.cpp:7
```

(MinGW on Windows doesn't have these checks; it still warns about mistakes.)

## Rebuild on every save

```sh
cxpm run --watch
```

## Pass arguments to your program

```sh
cxpm run -- --name Ada input.txt
```

## Start from a template

```sh
cxpm init greeter --template cli     # a command-line tool (CLI11 + fmt)
cxpm init mylib --template lib       # a library with a test (doctest)
```

| Template | What you get | Try |
|---|---|---|
| `app` (default) | `src/main.cpp` printing a greeting | `cxpm run` |
| `cli` | a tool with options and `--help` | `cxpm run -- --help` |
| `lib` | `include/mylib/mylib.hpp`, `src/mylib.cpp`, a test | `cxpm test` |

Use a `lib` project from another project:

```sh
cxpm add mylib --path ../mylib
```

Next: [Add a library](add-a-library.md).
