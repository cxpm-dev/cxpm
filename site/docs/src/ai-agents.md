# Use with an AI coding agent

Coding agents (Claude Code, Cursor, Copilot, Codex, ...) can drive cxpm
themselves: it's a few short commands, and when something goes wrong the
error says what to run next.

## Tell your agent about cxpm

Put this in your project's instructions file (`AGENTS.md`, `CLAUDE.md`,
`.cursorrules`, ...):

```markdown
This is a C++ project built with cxpm (https://cxpm.dev/llms.txt).

- Build and run: `cxpm run`. Tests: `cxpm test`. Release: `cxpm build --release`.
- Add a library: `cxpm add NAME` (find names with `cxpm search TERM`).
  Don't write a CMakeLists.txt and don't download libraries by hand.
- Code goes in `src/`, tests in `tests/`. Settings are in `cxpm.toml`.
- When a command fails, read the `hint:` and `error:` lines: they name the fix.
```

## Ask for what you want

```text
Make a small raylib game where a ball bounces around the window.
Use cxpm.
```

The agent runs something like:

```sh
cxpm init bounce
cd bounce
cxpm add raylib
cxpm run
```

## When the agent forgets a library

Agents often write an `#include` and forget to add the library. The build
says which one to add:

```
hint: src/main.cpp includes <nlohmann/json.hpp>, from the nlohmann-json library: cxpm add nlohmann-json
error: build failed
```

Other mistakes get the same kind of answer:

```
error: `fmtlib` is not in the registry (similar: fmt, spdlog).
error: no version of `fmt` matches 99 (available: 11.0.2, 12.2.1)
```

## Good to know

- cxpm never stops to ask a question when the agent runs it, so it can't
  hang waiting for input.
- Your program's output goes to stdout and cxpm's messages to stderr, so
  the agent can tell them apart.
- `cxpm doctor --json` and `cxpm search --json` give answers a program can
  read.
- Everything about cxpm on one page, for an agent to read:
  [cxpm.dev/llms.txt](https://cxpm.dev/llms.txt).
