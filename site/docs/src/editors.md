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

Run and debug from the terminal:

```sh
cxpm run --watch
```

## CLion, Neovim, Zed, Emacs, ...

Any editor with clangd support works with no setup. In CLion, open
`compile_commands.json` and choose "Open as Project".

## Single files

`cxpm run hello.cpp` writes a `compile_commands.json` next to the file, so the
editor finds that file's libraries too.
