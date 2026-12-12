#!/usr/bin/env bash
# Check that the package manifests fill in and parse, with made-up checksums.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for f in cxpm-x86_64-pc-windows-msvc.zip cxpm-x86_64-unknown-linux-musl.tar.gz \
         cxpm-aarch64-apple-darwin.tar.gz cxpm-x86_64-apple-darwin.tar.gz; do
  printf '%064d  %s\n' 7 "$f" >"$work/$f.sha256"
done
"$root/scripts/package-manifests.sh" 9.8.7 "$work" "$work/out" >/dev/null
python3 -c "import json,sys; d=json.load(open(sys.argv[1])); assert d['version']=='9.8.7', d" "$work/out/scoop/cxpm.json"
grep -q 'InstallerSha256: 0*7$' "$work/out/winget/9.8.7/cxpm-dev.cxpm.installer.yaml"
grep -q 'version "9.8.7"' "$work/out/homebrew/cxpm.rb"
if command -v ruby >/dev/null; then ruby -c "$work/out/homebrew/cxpm.rb" >/dev/null; fi
bash -n "$work/out/aur/PKGBUILD"
grep -q '^pkgver=9.8.7$' "$work/out/aur/PKGBUILD"
echo "ok       packaging manifests"
# The release workflow takes its notes from CHANGELOG.md.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
"$root/scripts/release-notes.sh" "$version" >/dev/null
echo "ok       release notes for $version"
