# Environment variables

| Variable | Effect | Example |
|---|---|---|
| `CXX`, `CC` | compiler to use (default `c++`; on Windows `clang++` if installed, else `g++`) | `CXX=g++ cxpm run` |
| `CXPM_HOME` | where downloaded libraries are kept (default `~/.cxpm`) | `CXPM_HOME=/data/cxpm` |
| `CXPM_INDEX_URL` | git repository to download the registry from; empty: never download | `CXPM_INDEX_URL= cxpm add fmt` |
| `CXPM_REGISTRY` | use this folder of recipes instead of the registry | `CXPM_REGISTRY=./my-recipes` |

On Windows (PowerShell): `$env:CXX = "g++"`, then run cxpm.
