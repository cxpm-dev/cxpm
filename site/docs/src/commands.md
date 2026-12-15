# Commands

## Everyday

| You want to... | Run |
|---|---|
| make a project | `cxpm init hello` |
| build and run | `cxpm run` |
| run one file, no project | `cxpm run hello.cpp` |
| rebuild and rerun on every save | `cxpm run --watch` |
| pass arguments to your program | `cxpm run -- --my-flag value` |
| make an optimized build | `cxpm build --release` |
| run the tests | `cxpm test` |
| format all your code (optional, needs clang-format) | `cxpm fmt` |
| add / remove a library | `cxpm add fmt`, `cxpm remove fmt` |
| find a library | `cxpm search json` |
| get the libraries after cloning a project | `cxpm install` |
| move libraries to newer versions | `cxpm update` |
| keep build files out of git | `cxpm gitignore` |
| check your setup | `cxpm doctor` |
| see all options | `cxpm --help`, `cxpm add --help`, ... |

## All commands

| Command | What it does |
|---|---|
| `cxpm init [path] [--name N] [-t app/cli/lib]` | Create a project; `-t` picks a template |
| `cxpm build [--release] [--static] [--lto] [-- args]` | Build. Arguments after `--` go to the build backend |
| `cxpm run [program] [build options] [-w] [-- args]` | Build and run a program. `-w`/`--watch`: again on every save |
| `cxpm run file.cpp [build options] [-w] [-- args]` | Build and run one file, no project |
| `cxpm test [filter] [-v] [-w] [-- args]` | Build and run the tests |
| `cxpm fmt [--check]` | Optional: format C++ files with clang-format (`--check` for CI); see [Format your code](format.md) |
| `cxpm export cmake [--force]` | Write a `CMakeLists.txt` for plain CMake; see [Switch to plain CMake](leave.md) |
| `cxpm add <library>... [--dev] [--git/--path/--url ...]` | Add libraries |
| `cxpm remove <library>...` | Remove libraries (also `cxpm rm`) |
| `cxpm search [term] [--json]` | List libraries in the registry |
| `cxpm gitignore` | Create `.gitignore`, or add to it, what cxpm generates: `build/`, `build-cmake/`, `compile_commands.json` (`cxpm init` does this too) |
| `cxpm doctor [--json]` | Check your setup; print the command that installs what's missing |
| `cxpm install` | Download and build libraries, following `cxpm.lock` |
| `cxpm update` | Move libraries to the newest allowed versions |

## Build options

| Option | Effect |
|---|---|
| `--release` | optimized build, no debug checks |
| `--static` | one self-contained program file |
| `--lto` | link-time optimization (smaller, faster programs) |
