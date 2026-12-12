# Trying cxpm (beta)

Thanks for testing! This takes about 15 minutes. What breaks or confuses you
is exactly what we want to hear about.

## 1. Install

Windows (PowerShell):

```powershell
irm https://cxpm.dev/install.ps1 | iex
```

Linux and macOS:

```sh
curl -fsSL https://cxpm.dev/install.sh | sh
```

Open a **new** terminal afterwards.

## 2. Check your setup

```sh
cxpm doctor
```

It checks your compiler and tools. If something is missing it prints the one
command that installs it. On Windows, both MinGW (gcc) and LLVM clang work.

## 3. Make a project

Follow ["Your first project"](../README.md#your-first-project) and
["Add a library"](../README.md#add-a-library) in the README: `cxpm init`,
`cxpm run`, `cxpm add fmt`.

## 4. Try your own code

The most useful test. Take a program you've already written, ideally one that
uses external libraries:

- Copy its `.cpp`/`.hpp` files into `src/` of a new cxpm project, then
  `cxpm add` the libraries it uses (`cxpm search` lists them).
- Or, if it already has a `CMakeLists.txt`, run `cxpm init` in its folder.

Then `cxpm run`. Editors with clangd (in VS Code: the "clangd" extension) find
the libraries by themselves after the first build.

## 5. Tell us

Anything that failed, was confusing, or took longer than it should:
[open an issue](https://github.com/cxpm-dev/cxpm/issues/new/choose) and
paste what `cxpm doctor` prints. "I expected X and got Y" is enough.
