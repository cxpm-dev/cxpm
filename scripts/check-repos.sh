#!/usr/bin/env bash
# Clone each repo in scripts/repos.txt (or the ones given) and run `cxpm build`
# with no setup, the way someone who just cloned it would. Prints one line per
# repo (ok / FAILED with the first error) and a total; with GITHUB_STEP_SUMMARY
# set, also a table. Always exits 0: it measures, it doesn't gate.
#   scripts/check-repos.sh                 # every repo in repos.txt
#   scripts/check-repos.sh antirez/kilo    # just these
#   scripts/check-repos.sh --list scripts/beginner-repos.txt
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo build --release -q --manifest-path "$root/Cargo.toml" || exit 1
cxpm="$root/target/release/cxpm"
export CXPM_HOME="${CXPM_HOME:-$work/home}"

list="$root/scripts/repos.txt"
if [ "${1:-}" = --list ]; then list=$2; shift 2; fi
if [ $# -gt 0 ]; then repos=("$@"); else
  repos=()  # (bash 3 on macOS has no mapfile)
  while read -r line; do repos+=("$line"); done < <(grep -vE '^[[:space:]]*(#|$)' "$list")
fi

# 20 minutes per repo, where there's a timeout command (macOS has none).
limit=""
if command -v timeout >/dev/null; then limit="timeout 1200"
elif command -v gtimeout >/dev/null; then limit="gtimeout 1200"; fi

ok=0; total=0; rows=""
for repo in "${repos[@]}"; do
  total=$((total + 1))
  dir="$work/$(echo "$repo" | tr '/' '_')"
  start=$SECONDS
  # Submodules in full (a shallow fetch misses pinned commits that aren't a
  # branch tip), and separately: one that fails doesn't stop the build.
  if ! git clone -q --depth 1 "https://github.com/$repo" "$dir" >"$work/clone.log" 2>&1; then
    status=FAILED; why="clone failed"
  else
    (cd "$dir" && git submodule update -q --init --recursive) >>"$work/clone.log" 2>&1 \
      || echo "        (some submodules of $repo didn't download)"
    if (cd "$dir" && $limit "$cxpm" build) >"$dir.log" 2>&1; then
      status=ok; why=""; ok=$((ok + 1))
    else
      status=FAILED
      # The error of the last attempt: after the repo's own build (Makefile...)
      # failed, the one cxpm's build ran into.
      why=$(sed -n '/building the sources directly instead/,$p' "$dir.log" | grep -q . \
        && sed -n '/building the sources directly instead/,$p' "$dir.log" || cat "$dir.log")
      why=$(printf '%s\n' "$why" | grep -m1 -E "error|Error|undefined reference|not found|can't" \
        | sed -E 's#'"$dir"'/?##g; s/[[:space:]]+/ /g' | cut -c1-160)
      [ -n "$why" ] || why=$(tail -1 "$dir.log" | cut -c1-160)
    fi
  fi
  printf '%-7s %-42s %4ss  %s\n' "$status" "$repo" "$((SECONDS - start))" "$why"
  if [ "$status" = FAILED ] && [ -n "${GITHUB_ACTIONS:-}" ] && [ -f "$dir.log" ]; then
    # In CI, the end of the build output, to see why without a rerun.
    grep -vE '^\[[0-9]+/[0-9]+\]' "$dir.log" | tail -25 | sed 's/^/          | /'
  fi
  rows+="| $repo | $status | ${why//|/\\|} |"$'\n'
  rm -rf "$dir"
done
echo "$ok of $total repos built with no setup"
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    echo "### Clone and build: $ok of $total"
    echo
    echo "| Repo | Result | First error |"
    echo "|---|---|---|"
    printf '%s' "$rows"
  } >>"$GITHUB_STEP_SUMMARY"
fi
exit 0
