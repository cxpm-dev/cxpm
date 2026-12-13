#!/usr/bin/env bash
# Recipe names a branch changes compared with <base> (a git ref): edited
# registry/index/<name>.toml or registry/tests/<name>[@<req>].cpp, and the libraries
# named on changed lines of registry/index/headers.txt. Space-separated.
#   scripts/changed-recipes.sh origin/main
set -euo pipefail
base=${1:?usage: changed-recipes.sh <base-ref>}
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
{
  git diff --name-only "$base"...HEAD -- registry/index registry/tests |
    sed -nE 's#^registry/(index|tests)/([^/@]+)(@[^/]*)?\.(toml|cpp)$#\2#p'
  git diff -U0 "$base"...HEAD -- registry/index/headers.txt |
    sed -nE 's/^\+[^+#[:space:]][^[:space:]]*[[:space:]]+([A-Za-z0-9_-]+).*/\1/p'
} | while read -r name; do
  # Deleted recipes have nothing left to check.
  [ -f "registry/index/$name.toml" ] && echo "$name"
done | sort -u | tr '\n' ' ' | sed 's/ $//'
