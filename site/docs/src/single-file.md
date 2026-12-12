# Run a single file

No project needed:

```sh
cxpm run hello.cpp
cxpm run hello.cpp -- some arguments
cxpm run hello.cpp --watch          # again on every save
```

## With libraries

Name them in a `// cxpm:` comment at the top:

```cpp
// cxpm: fmt
#include <fmt/core.h>

int main() {
    fmt::print("Hello, {}!\n", "world");
}
```

More than one, a version, or a C++ standard:

```cpp
// cxpm: fmt@11 spdlog std=c++23
```

Your editor finds the libraries too, after the first run.

When the file grows into a real program, make a project:

```sh
cxpm init myprogram
```
