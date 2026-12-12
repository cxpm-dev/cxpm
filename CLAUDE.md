# CLAUDE.md

cxpm is a Bun-inspired, all-in-one C++ toolchain written in Rust.

**Read `docs/PLAN.md` first.** It has the decisions, architecture, current phase,
the design for the next steps, and the gate each phase must pass.

## Rules

- **The repo is public at `cxpm-dev/cxpm`** (since 2026-12-12). Never publish crates, tag releases,
  submit packages or deploy the site without the owner saying so.
- **`main` is protected** (since 2026-12-12): every change goes through a pull request whose CI
  passes on Linux, Windows (clang and MinGW) and macOS; no direct pushes, even for admins.
  Releases: bump the version and CHANGELOG in a PR, merge it, then tag the merged commit.
  Local commits at the end of each phase are fine (end messages with the
  Co-Authored-By line from your environment).
- **Keep it simple but functional.** No speculative features, no big dependencies
  where a standard CLI tool works. Library crates never depend on each other; only
  `crates/cli` connects them.
- **Always test.** Every change comes with tests. Review snapshot diffs by eye.
- After finishing a phase: update `docs/PLAN.md` (status + current phase), the
  wiki (what works, limitations), then commit.
- **User docs = how to get the job done.** The wiki (`site/docs/src/`, mdBook,
  published at cxpm.dev/docs) has one page per task: a short intro, the command
  or file as an example, what you get. Easy to read, concise, always examples.
  No internals (caches, hidden folders, flags, why it works): those go in the
  wiki's separate `how-it-works/` section; developer material in
  `CONTRIBUTING.md`. The README is a short front page linking to the wiki.
  `scripts/check-site.sh` builds it and checks every link.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
CI=1 cargo test --workspace --no-fail-fast   # CI=1: missing tools fail instead of skip
INSTA_UPDATE=new cargo test ...              # writes .snap.new files to review
```

Tests need: a C++ compiler, `ninja`, `cmake`, `git`, `curl`, `tar`, `pkg-config`, `clang-format`.
End-to-end tests never use the network; real-package checks live in `scripts/`.
