# Install

**Windows** (PowerShell):

```powershell
irm https://cxpm.dev/install.ps1 | iex
```

**Linux and macOS:**

```sh
curl -fsSL https://cxpm.dev/install.sh | sh
```

Open a **new** terminal, then check your setup:

```sh
cxpm doctor
```

```
  ok        C++ compiler  c++ (GCC) 15.2.1 (`c++`; compiles and runs a test program)
  ok        sanitizers    work (debug builds catch memory bugs)
  ok        ninja         not installed; cxpm downloads ninja 1.13.2 on the first build
  WARN      cmake         not found (builds most libraries)
  ...
  optional  clang-format  not found (only for `cxpm fmt`, the code formatter)
To install what's missing:
  sudo apt install cmake
Optional, only if you want them (cxpm works without):
  sudo apt install clang-format
```

Run the command it prints, and you're ready. Tools marked `optional` are only
for one extra feature; you can skip them. To update cxpm later, run the
install command again.

## With a package manager

**Homebrew** (macOS and Linux), also installs CMake and Ninja:

```sh
brew install cxpm-dev/tap/cxpm
```

**Scoop** (Windows):

```powershell
scoop bucket add cxpm https://github.com/cxpm-dev/scoop-bucket
scoop install cxpm
```

Update with `brew upgrade cxpm` or `scoop update cxpm`.

## Installing a compiler yourself

**Windows**, either of these:

- **MinGW (gcc)**, what many courses use. Already have it (`g++ --version`
  works)? Then you only need:

  ```powershell
  winget install Kitware.CMake Git.Git
  ```

  Otherwise install [MSYS2](https://www.msys2.org), and in its "MSYS2 UCRT64"
  terminal run:

  ```sh
  pacman -S mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-cmake mingw-w64-ucrt-x86_64-ninja mingw-w64-ucrt-x86_64-pkgconf mingw-w64-ucrt-x86_64-clang-tools-extra
  ```

  Then add `C:\msys64\ucrt64\bin` to your `PATH`, and run
  `winget install Git.Git`. Programs you build also run on PCs without MinGW.

- **LLVM + Visual Studio:**
  1. [Visual Studio](https://visualstudio.microsoft.com/) or its Build Tools,
     with the **"Desktop development with C++"** workload
  2. [LLVM](https://github.com/llvm/llvm-project/releases), with its `bin`
     folder on `PATH` (Visual Studio 2026 needs LLVM 22 or newer)
  3. `winget install Kitware.CMake Git.Git`

With both installed, cxpm uses clang. To pick one yourself: set `CXX=g++` or
`CXX=clang++`.

**Debian/Ubuntu:**

```sh
sudo apt install build-essential cmake pkg-config git curl clang-format
```

**Fedora:**

```sh
sudo dnf install gcc-c++ cmake pkgconf git curl clang-tools-extra
```

**Arch:**

```sh
sudo pacman -S base-devel cmake pkgconf git curl clang
```

**macOS** (with [Homebrew](https://brew.sh)):

```sh
xcode-select --install
brew install cmake pkgconf clang-format
```

`clang-format` (and MSYS2's `clang-tools-extra`) in these commands is
optional: it's only for [`cxpm fmt`](format.md).

## Other systems

No prebuilt cxpm for your system (ARM Linux, ARM Windows)? Build it with
[Rust](https://rustup.rs):

```sh
cargo install --git https://github.com/cxpm-dev/cxpm cxpm-cli
```
