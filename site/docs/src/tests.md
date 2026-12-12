# Write tests

```sh
cxpm add --dev doctest
```

Each `.cpp` file in `tests/` is a test program. `tests/math.cpp`:

```cpp
#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include <doctest/doctest.h>

TEST_CASE("adding") {
    CHECK(1 + 1 == 2);
}
```

```sh
cxpm test             # build and run every test
cxpm test math        # only tests whose name contains "math"
cxpm test -v          # also show the output of passing tests
cxpm test --watch     # again on every save
```

A test passes when its program exits with 0, so simple checks need no
framework:

```cpp
#include <cassert>

int main() {
    assert(2 + 2 == 4);
}
```

## Test your program's code

Tests find your program's headers (`include/`, `libs/`), so header-only code
works as is. To test functions from your `.cpp` files, move those files (not
`main.cpp`) into a library in `cxpm.toml`; the program and every test link it:

```toml
[targets.core]
type = "lib"
sources = ["src/util.cpp"]
include = ["include"]

[targets.game]
type = "bin"
sources = ["src/main.cpp"]
```

`tests/util.cpp`:

```cpp
#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include <doctest/doctest.h>
#include "util.h"

TEST_CASE("twice") {
    CHECK(twice(21) == 42);
}
```

More in [Libraries and programs in one project](targets.md).

Other test libraries: `catch2`, `googletest`, `trompeloeil` (mocks),
`benchmark`.
