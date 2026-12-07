#!/usr/bin/env bash
# Check install.sh without the network: package the local build the way the
# release workflow does, then install it into a throwaway home folder.
#
#   scripts/check-install.sh                 # builds target/release/cxpm
#   scripts/check-install.sh path/to/cxpm-x86_64-unknown-linux-musl.tar.gz
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) echo "no release target for this system"; exit 1 ;;
esac
file="cxpm-$target.tar.gz"
mkdir -p "$work/release"
if [ $# -gt 0 ]; then
  cp "$1" "$work/release/$file"
else
  cargo build --release -q --manifest-path "$root/Cargo.toml"
  tar -czf "$work/release/$file" -C "$root/target/release" cxpm
fi
sum() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi; }
(cd "$work/release" && sum "$file" >"$file.sha256")

home="$work/home"
mkdir -p "$home"
install() { HOME="$home" SHELL=/bin/bash CXPM_DOWNLOAD="file://$work/release" sh "$root/install.sh"; }
rc="$home/.bashrc"
[ "$(uname -s)" = Darwin ] && rc="$home/.bash_profile"

fail() { echo "FAILED: $*"; exit 1; }

out=$(install 2>&1) || fail "install.sh exited with an error"
echo "$out"
case "$out" in *MISSING*) fail "cxpm doctor reports missing tools" ;; esac
"$home/.cxpm/bin/cxpm" --version | grep -q '^cxpm ' || fail "installed cxpm doesn't run"
[ "$(grep -c '.cxpm/bin' "$rc")" = 1 ] || fail "PATH line missing from $rc"

install >/dev/null || fail "second install failed"
[ "$(grep -c '.cxpm/bin' "$rc")" = 1 ] || fail "second install added PATH again"

# The new PATH line works, and puts cxpm first.
found=$(HOME="$home" bash -c ". '$rc'; command -v cxpm")
[ "$found" = "$home/.cxpm/bin/cxpm" ] || fail "PATH from $rc finds $found"

echo "corrupt" >"$work/release/$file.sha256"
install >/dev/null 2>&1 && fail "accepted a bad checksum"

echo "ok       install.sh"
