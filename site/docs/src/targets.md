# Libraries and programs in one project

List *targets* in `cxpm.toml`:

```toml
[targets.mathlib]
type = "lib"
sources = ["lib/**/*.cpp"]
include = ["lib/include"]      # headers other targets can #include

[targets.calc]
type = "bin"                   # sources default to src/**/*.cpp

[targets.unit]
type = "test"
sources = ["tests/unit/*.cpp"]
```

Programs and tests link the libraries automatically.

```sh
cxpm run calc     # run one program
cxpm test         # run the tests
```
