# Troubleshooting

**Run `cxpm doctor` first.** It checks everything and prints the command that
installs what's missing.

## "`cmake` was not found on PATH"

(or `git`, `curl`, `clang-format`.) Install it ([Install](install.md)), then
open a new terminal.

## "Xpm Error: Cannot open file."

A different program called `cxpm` (from libXpm) runs instead. Open a new
terminal. Still there? Run this, and add the same line to your shell's startup
file (`~/.bashrc`):

```sh
export PATH="$HOME/.cxpm/bin:$PATH"
```

## "hint: ... includes "X.h", but the file is x.h"

Linux tells upper and lower case apart in file names; Windows and macOS don't.
Make the `#include` match the file's name exactly:

```cpp
#include "Backend_impl.hpp"   // the file is Backend_impl.hpp
```

## "hint: this code uses termios.h, which Windows doesn't have"

The program was written for Linux or macOS. On Windows, build and run it in
[WSL](https://learn.microsoft.com/windows/wsl/install).

## "hint: src/main.cpp includes <nlohmann/json.hpp>, from the nlohmann-json library"

The code uses a library the project doesn't have yet. Run the command at the
end of the hint, then build again:

```sh
cxpm add nlohmann-json
```

For a single file, add the library to its `// cxpm:` line instead
([single file](single-file.md)):

```cpp
// cxpm: nlohmann-json
```

## "needs system libraries that seem to be missing"

Some libraries (SDL, GLFW, raylib on Linux) need your system's window and
graphics libraries. Run the install command cxpm prints, then build again.

## A library fails to build

Try another version, or turn off the part that fails:

```sh
cxpm add fmt@11
cxpm add NAME --cmake-arg -DSOME_OPTION=OFF
```

## "`NAME` doesn't build on Windows with MinGW yet"

That library doesn't work with this compiler yet; the message says why. Use
the other Windows compiler (see [Install](install.md)), or another library.

## "no version of `X` satisfies every requirement"

Two libraries need versions of `X` that don't fit together; the message says
which. Change one of them in `cxpm.toml`.

## "AddressSanitizer" or "runtime error" when running

A real bug in your program. The first `#0 ... file.cpp:LINE` line in your code
is where it happened. "LeakSanitizer" means memory was never freed.

- Under a debugger: set `ASAN_OPTIONS=detect_leaks=0`.
- Turn the checks off: `sanitize = false` under `[build]` in `cxpm.toml`.

## My editor can't find headers

```sh
cxpm build
```

See [Your editor](editors.md).

## Windows: errors inside Visual Studio's headers

Update LLVM.

## "unrecognized command-line option '-std=c++20'"

Your compiler is older than C++20 (old MinGW versions are). Update it, or set
the standard in `cxpm.toml`:

```toml
[package]
std = "c++17"
```

## "couldn't update the package list"

cxpm is offline (or GitHub is unreachable) and uses the list it has. Nothing to
do; it tries again later.

## Start fresh

Delete `build/` in your project. To also clear downloaded libraries, delete
`~/.cxpm` (`%USERPROFILE%\.cxpm` on Windows); cxpm downloads them again when
needed.

## Still stuck?

[Open an issue](https://github.com/cxpm-dev/cxpm/issues/new/choose) with the
command, its output, and what `cxpm doctor` prints.
