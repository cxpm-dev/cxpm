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

Other test libraries: `catch2`, `googletest`, `trompeloeil` (mocks),
`benchmark`.
