# Single files and doctor

## Single files (`cxpm run hello.cpp`)

- cxpm makes a hidden project for the file under
  `~/.cxpm/scripts/<name>-<hash of its path>/`, with its own lockfile and build
  folder. The file is compiled where it is, so `#include "x.h"` next to it works.
- The `// cxpm:` comment lines become that project's `[dependencies]` and `std`.
- For editors, cxpm writes a `compile_commands.json` next to the file, shared by
  the scripts in that folder. It never overwrites one another tool wrote, and
  writes none if the folder or a parent folder already has one (for example
  inside a project), because it would hide that one from the editor.

## `cxpm doctor`

It builds and runs a tiny program with your compiler, does the same with the
sanitizers on, and looks for the other tools. For whatever is missing it
prints one install command for your system's package manager (apt, dnf,
pacman, brew or winget).
