# cxpm

**One tool to create, build, run, test and add libraries to C++ projects.**

```sh
cxpm init hello      # make a project
cd hello
cxpm add fmt         # add a library
cxpm run             # build and run it
```

No CMake files to write, no manual downloads, no "how do I link this?". If
you ever want to leave, `cxpm export cmake` writes a normal `CMakeLists.txt`.

Works on Linux, macOS and Windows (MinGW or LLVM clang).

**Start here:** [Install](install.md), then [Your first project](first-project.md).

| I want to... | Page |
|---|---|
| build code I already have, or someone's repo (`g++ *.cpp`) | [Use your existing code](existing-code.md) |
| use a library like fmt, SDL or sqlite | [Add a library](add-a-library.md) |
| run one `.cpp` file quickly | [Run a single file](single-file.md) |
| write tests | [Write tests](tests.md) |
| get autocomplete in VS Code | [Your editor](editors.md) |
| use cxpm with my CMake project | [Existing CMake projects](cmake.md) |
| fix an error | [Troubleshooting](troubleshooting.md) |
| see every command | [Commands](commands.md) |

> **1.0:** your `cxpm.toml` and `cxpm.lock` keep working with every 1.x
> version ([stability](stability.md)). Something broke?
> [Tell us](https://github.com/cxpm-dev/cxpm/issues).
