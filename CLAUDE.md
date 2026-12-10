# CLAUDE.md

cxpm is a Bun-inspired, all-in-one C++ toolchain written in Rust.

**Read `docs/PLAN.md` first.** It has the decisions, architecture, current phase,
the design for the next steps, and the gate each phase must pass.

## Rules

- **The repo is private at `cxpm-dev/cxpm`.** Never make it public or publish crates; the owner decides when.
  Local commits at the end of each phase are fine (end messages with the
  Co-Authored-By line from your environment).
- **Keep it simple but functional.** No speculative features, no big dependencies
  where a standard CLI tool works. Library crates never depend on each other; only
  `crates/cli` connects them.
- **Always test.** Every change comes with tests. Review snapshot diffs by eye.
- After finishing a phase: update `docs/PLAN.md` (status + current phase), the
  README (what works, limitations), then commit.
- **README = how to get the job done**: the command, the file to write, what you
  get. No internals (caches, hidden folders, flags, why it works). Those go in
  `docs/HOW-IT-WORKS.md`; developer material in `CONTRIBUTING.md`.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
CI=1 cargo test --workspace --no-fail-fast   # CI=1: missing tools fail instead of skip
INSTA_UPDATE=new cargo test ...              # writes .snap.new files to review
```

Tests need: a C++ compiler, `ninja`, `cmake`, `git`, `curl`, `tar`, `pkg-config`, `clang-format`.
End-to-end tests never use the network; real-package checks live in `scripts/`.
