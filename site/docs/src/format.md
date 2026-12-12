# Format your code (optional)

`cxpm fmt` tidies the layout of every C++ file in your project: indentation,
spaces, braces, line breaks. It's **optional**: everything else in cxpm works
without it.

```sh
cxpm fmt           # format all your files
cxpm fmt --check   # only report unformatted files (for CI or assignments)
```

Before:

```cpp
int main(){int x=1;
  if(x>0){std::cout<<"hi\n";}
}
```

After:

```cpp
int main() {
    int x = 1;
    if (x > 0) {
        std::cout << "hi\n";
    }
}
```

## Install clang-format (once)

`cxpm fmt` needs `clang-format`. `cxpm doctor` prints the right command for
your system, for example:

| System | Command |
|---|---|
| Windows with MinGW (MSYS2) | in the "MSYS2 UCRT64" terminal: `pacman -S mingw-w64-ucrt-x86_64-clang-tools-extra` |
| Windows with LLVM | already included |
| Debian/Ubuntu | `sudo apt install clang-format` |
| Fedora | `sudo dnf install clang-tools-extra` |
| Arch | `sudo pacman -S clang` |
| macOS | `brew install clang-format` |

## Your own style

Put a `.clang-format` file in your project folder:

```yaml
BasedOnStyle: Google
IndentWidth: 4
```

Without one, clang-format's default (LLVM) style is used.

## Format on save

In VS Code with the clangd extension, turn on **Editor: Format On Save** in
the settings. It uses the same `.clang-format` file.
