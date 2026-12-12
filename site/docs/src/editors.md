# Your editor

Build once, and your editor knows every library's headers:

```sh
cxpm build
```

cxpm writes `compile_commands.json` in your project, which editors read.

## VS Code

Pick one:

- **clangd extension** (recommended): install "clangd" from the Extensions
  view. Nothing else to set up.
- **Microsoft C/C++ extension**: add this to `.vscode/settings.json` in your
  project:

  ```json
  {
    "C_Cpp.default.compileCommands": "${workspaceFolder}/compile_commands.json"
  }
  ```

### Debug with F5

Build once in VS Code's terminal:

```sh
cxpm run
```

cxpm adds `.vscode/launch.json` and `.vscode/tasks.json`. Now set a
breakpoint (click left of a line number) and press **F5**: cxpm builds, and
the program stops at your breakpoint. With several programs, pick one in the
Run and Debug view.

You need the **Microsoft C/C++ extension** for debugging, and a debugger:

| Your setup | Debugger | Usually |
|---|---|---|
| Windows, MinGW | gdb | comes with MinGW (MSYS2: `pacman -S mingw-w64-ucrt-x86_64-gdb`) |
| Windows, clang | Visual Studio's | comes with Visual Studio |
| Linux | gdb | `sudo apt install gdb` |
| macOS | lldb | comes with Xcode's command line tools |

Changed `launch.json` yourself? Delete its first line (`// Written by cxpm...`)
and cxpm leaves it alone.

To rebuild and restart on every save instead:

```sh
cxpm run --watch
```

## CLion, Neovim, Zed, Emacs, ...

Any editor with clangd support works with no setup. In CLion, open
`compile_commands.json` and choose "Open as Project".

## Single files

`cxpm run hello.cpp` writes a `compile_commands.json` next to the file, so the
editor finds that file's libraries too.
