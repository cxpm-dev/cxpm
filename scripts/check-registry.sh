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
# Windows: TEMP is often an 8.3 short path (C:/Users/RUNNER~1/...). CMake
# expands those, and Boost's install code then compares the two forms as
# text and fails; users' stores (%USERPROFILE%/.cxpm) are long paths.
if command -v cygpath >/dev/null; then work=$(cygpath -m -l "$work"); fi
trap 'rm -rf "$work"' EXIT

cargo build --release -q --manifest-path "$root/Cargo.toml" || exit 1
cxpm="$root/target/release/cxpm"
export CXPM_REGISTRY="$root/registry/index"
export CXPM_HOME="${CXPM_HOME:-$work/home}"

if [ $# -gt 0 ]; then names=("$@"); else
  names=(); for f in "$root"/registry/index/*.toml; do names+=("$(basename "$f" .toml)"); done
fi

# Older versions some code still needs get their own test: tests/<name>@<req>.cpp.
checks=()
for name in "${names[@]}"; do
  checks+=("$name")
  for f in "$root/registry/tests/$name@"*.cpp; do
    [ -f "$f" ] && checks+=("$(basename "$f" .cpp)")
  done
done

failed=0
for check in "${checks[@]}"; do
  name=${check%@*}
  test="$root/registry/tests/$check.cpp"
  if [ ! -f "$test" ]; then echo "MISSING  $name (no registry/tests/$name.cpp)"; failed=1; continue; fi
  dir="$work/$check"
  "$cxpm" init "$dir" --name check >/dev/null 2>&1
  cp "$test" "$dir/src/main.cpp"
  start=$SECONDS
  # 1. cxpm add + run (debug, with sanitizers), then an optimized build.
  # 2. cxpm export cmake, then build and run with plain CMake (checks the
  #    recipe's cmake-package/cmake-targets). Without cxpm's folder, so the
  #    exported file downloads and builds the library itself.
  if (cd "$dir" && "$cxpm" add "$check" && "$cxpm" run && "$cxpm" run --release \
      && configure=$("$cxpm" export cmake) && export CXPM_HOME="$work/no-cxpm" && eval "$configure" \
      && cmake --build build-cmake && ./build-cmake/check) >"$dir/log" 2>&1; then
    # headers.txt: each include mapped to this library is in its include folders.
    if missing=$(python3 -I - "$root/registry/index/headers.txt" "$name" "$dir/compile_commands.json" <<'PY'
import json, os, sys
headers, name, db = sys.argv[1:]
dirs = set()
for c in json.load(open(db)):
    args = c["arguments"]
    for i, a in enumerate(args):
        for flag in ("-I", "-isystem"):
            if a == flag and i + 1 < len(args):
                dirs.add(args[i + 1])
            elif a.startswith(flag) and len(a) > len(flag):
                dirs.add(a[len(flag):])
bad = []
for line in open(headers):
    parts = line.split("#")[0].split()
    if len(parts) == 2 and parts[1] == name:
        if not any(os.path.exists(os.path.join(d, parts[0])) for d in dirs):
            bad.append(parts[0])
print(" ".join(bad))
sys.exit(1 if bad else 0)
PY
    ); then
      echo "ok       $check ($((SECONDS - start))s)"
    else
      echo "FAILED   $check: headers.txt names $missing, not in its include folders"; failed=1
    fi
  elif grep -q "doesn't build on" "$dir/log"; then
    echo "skip     $check ($(grep -o "doesn't build on [^:]*" "$dir/log" | head -1 | sed 's/ yet$//'))"
  else
    echo "FAILED   $check"; tail -25 "$dir/log" | sed 's/^/         /'; failed=1
  fi
done
exit $failed
