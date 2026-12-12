# cxpm.toml

`cxpm init` writes it and `cxpm add` keeps it up to date; you can also edit it
by hand.

```toml
[package]
name = "hello"
version = "0.1.0"
std = "c++20"           # C++ standard: c++17, c++20, c++23, ...

[build]
backend = "native"      # "native": cxpm builds src/ itself; "cmake": your CMakeLists.txt
sanitize = true         # debug builds catch memory bugs

[dependencies]
fmt     = "12.2.1"                         # at least 12.2.1, below 13
json    = { version = "^3", cmake-args = ["-DJSON_Diagnostics=ON"] }
mylib   = { git = "https://github.com/me/mylib", tag = "v1.2" }   # or branch / rev
zlib    = { url = "https://example.com/zlib-1.3.1.tar.gz", sha256 = "..." }
local   = { path = "../local" }

[dev-dependencies]      # only for your tests
doctest = "2"
```

## Versions

| You write | You get |
|---|---|
| `"12"` or `"^12"` | the newest 12.x |
| `"12.2.1"` | 12.2.1 or newer, below 13 |
| `"~12.2"` | the newest 12.2.x |
| `"=12.2.1"` | exactly 12.2.1 |

`cxpm.lock` records the exact versions in use; commit it.

## Targets

Several libraries and programs in one project:
see [Libraries and programs in one project](targets.md).

```toml
[targets.mathlib]
type = "lib"                   # lib, bin or test
sources = ["lib/**/*.cpp"]     # default: src/**/*.cpp
include = ["lib/include"]

[targets.game]
type = "bin"
link = ["libs/libglfw3.a", "opengl32"]   # prebuilt library files, system libraries
```

`link` applies to all programs and tests; see
[Use your existing code](existing-code.md).
