#!/usr/bin/env bash
# Build and run a small program against every built-in recipe, the way a user
# would (`cxpm add <name>` then `cxpm run`), then again with plain CMake via
# `cxpm export cmake`. Needs the network.
#
#   scripts/check-registry.sh            # every recipe
#   scripts/check-registry.sh fmt glm    # just these
#
# Uses an isolated store, deleted afterwards, unless CXPM_HOME is set (set it to
# reuse downloads). Building every recipe takes a few GB: prefer the "Registry
# check" GitHub workflow over running all of them locally.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo build --release -q --manifest-path "$root/Cargo.toml" || exit 1
cxpm="$root/target/release/cxpm"
export CXPM_REGISTRY="$root/registry/index"
export CXPM_HOME="${CXPM_HOME:-$work/home}"

if [ $# -gt 0 ]; then names=("$@"); else
  names=(); for f in "$root"/registry/index/*.toml; do names+=("$(basename "$f" .toml)"); done
fi

failed=0
for name in "${names[@]}"; do
  test="$root/registry/tests/$name.cpp"
  if [ ! -f "$test" ]; then echo "MISSING  $name (no registry/tests/$name.cpp)"; failed=1; continue; fi
  dir="$work/$name"
  "$cxpm" init "$dir" --name check >/dev/null 2>&1
  cp "$test" "$dir/src/main.cpp"
  start=$SECONDS
  # 1. cxpm add + run (debug, with sanitizers), then an optimized build.
  # 2. cxpm export cmake, then build and run with plain CMake (checks the
  #    recipe's cmake-package/cmake-targets).
  if (cd "$dir" && "$cxpm" add "$name" && "$cxpm" run && "$cxpm" run --release \
      && configure=$("$cxpm" export cmake) && eval "$configure" \
      && cmake --build build-cmake && ./build-cmake/check) >"$dir/log" 2>&1; then
    echo "ok       $name ($((SECONDS - start))s)"
  elif grep -q "doesn't build on" "$dir/log"; then
    echo "skip     $name ($(grep -o "doesn't build on [^:]*" "$dir/log" | head -1 | sed 's/ yet$//'))"
  else
    echo "FAILED   $name"; tail -25 "$dir/log" | sed 's/^/         /'; failed=1
  fi
done
exit $failed
