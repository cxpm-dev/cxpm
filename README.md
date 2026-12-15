# cxpm

**One tool to create, build, run, test and add libraries to C++ projects.**

```sh
cxpm init hello      # make a project
cd hello
cxpm add fmt         # add a library
cxpm run             # build and run it
```

No CMake files to write, no manual downloads, no "how do I link this?". If you
ever want to leave, `cxpm export cmake` writes a normal `CMakeLists.txt`
([switch to plain CMake](https://cxpm.dev/docs/leave.html)).

Works on Linux, macOS and Windows (MinGW or LLVM clang), with
[135 libraries](https://cxpm.dev/docs/library-list.html) you can add by name,
and almost any other library from GitHub.

> **1.0:** your `cxpm.toml` and `cxpm.lock` keep working with every 1.x version
> ([stability](https://cxpm.dev/docs/stability.html)). Something broke?
> [Tell us](https://github.com/cxpm-dev/cxpm/issues).

## Install

**Windows** (PowerShell):

```powershell
irm https://cxpm.dev/install.ps1 | iex
```

**Linux and macOS:**

```sh
curl -fsSL https://cxpm.dev/install.sh | sh
```

Or with [Homebrew or Scoop](https://cxpm.dev/docs/install.html#with-a-package-manager):
`brew install cxpm-dev/tap/cxpm`.

Then open a new terminal and run `cxpm doctor`: it checks your setup and prints
the command that installs anything missing.

## Docs

**[cxpm.dev/docs](https://cxpm.dev/docs/)**, with examples for everything:

- [Your first project](https://cxpm.dev/docs/first-project.html)
- [Coming from CMake, vcpkg, Conan or xmake](https://cxpm.dev/docs/other-tools.html)
- [Add a library](https://cxpm.dev/docs/add-a-library.html) ·
  [Library list](https://cxpm.dev/docs/library-list.html)
- [Run a single file](https://cxpm.dev/docs/single-file.html)
- [Write tests](https://cxpm.dev/docs/tests.html)
- [Your editor](https://cxpm.dev/docs/editors.html) (VS Code, CLion, ...)
- [Use with an AI coding agent](https://cxpm.dev/docs/ai-agents.html)
- [Existing CMake projects](https://cxpm.dev/docs/cmake.html)
- [Troubleshooting](https://cxpm.dev/docs/troubleshooting.html)
- [Commands](https://cxpm.dev/docs/commands.html) ·
  [cxpm.toml](https://cxpm.dev/docs/cxpm-toml.html)
- [How it works](https://cxpm.dev/docs/how-it-works/)

The docs' source is in [`site/docs/`](site/docs/src/SUMMARY.md).

## How it's made

cxpm is written with a lot of help from AI (Claude Code), and every change
is checked before it ships:

- each pull request builds and runs the tests on Linux, macOS and Windows
  (clang and MinGW);
- every library on the [list](https://cxpm.dev/docs/library-list.html) is
  built and used by a test program, every week, on each system it supports;
- real projects from GitHub, including
  [30 written by beginners](scripts/beginner-repos.txt), are built with
  `cxpm run` and nothing else set up.

## Contributing

Bugs, library requests and fixes are welcome, including AI-assisted ones:
[CONTRIBUTING.md](CONTRIBUTING.md). Security problems: [SECURITY.md](SECURITY.md).

Bluesky [@cxpm.dev](https://bsky.app/profile/cxpm.dev) · X
[@cxpmdev](https://x.com/cxpmdev) · hello@cxpm.dev

## License

[Apache License 2.0](LICENSE). Contributions are welcome from anyone, including
AI-assisted ones.

"cxpm" is the project's name, not a licensed asset: the license doesn't grant
the right to use it for forks or derived products (section 6).
