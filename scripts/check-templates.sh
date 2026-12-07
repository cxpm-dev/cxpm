#!/usr/bin/env bash
# Create a project from every `cxpm init --template` and use it the way its
# "next steps" say. Needs the network (templates use registry packages).
#
# Uses an isolated store unless CXPM_HOME is set (set it to reuse downloads).
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo build --release -q --manifest-path "$root/Cargo.toml" || exit 1
cxpm="$root/target/release/cxpm"
export CXPM_REGISTRY="$root/registry/index"
export CXPM_HOME="${CXPM_HOME:-$work/home}"

failed=0
check() { # name, expected output, command...
  local name=$1 expected=$2; shift 2
  local out
  # tr: Windows programs end lines with \r\n.
  if out=$(cd "$work/$name" && "$@" 2>"$work/$name.log" | tr -d '\r') && [ "$out" = "$expected" ]; then
    echo "ok       $name: $*"
  else
    echo "FAILED   $name: $* (got: $out)"; tail -25 "$work/$name.log" | sed 's/^/         /'; failed=1
  fi
}

"$cxpm" init "$work/app" --template app 2>/dev/null
check app "Hello from cxpm!" "$cxpm" run

"$cxpm" init "$work/cli" --template cli 2>/dev/null
check cli "Hello, Ada!!!
Hello, Ada!!!" "$cxpm" run -- Ada -n 2 --shout

"$cxpm" init "$work/my-lib" --template lib 2>/dev/null
check my-lib "" "$cxpm" test

# The library, used from another project as a path dependency.
"$cxpm" init "$work/user" 2>/dev/null
printf '#include <iostream>\n#include "my-lib/my-lib.hpp"\nint main() { std::cout << my_lib::greet("user") << "\\n"; }\n' \
  >"$work/user/src/main.cpp"
(cd "$work/user" && "$cxpm" add my-lib --path ../my-lib >/dev/null 2>&1)
check user "Hello, user!" "$cxpm" run

exit $failed
