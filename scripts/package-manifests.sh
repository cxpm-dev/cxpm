#!/usr/bin/env bash
# Fill in the package manager manifests (packaging/templates) for a release.
#
#   gh release download v1.0.0 --pattern '*.sha256' --dir /tmp/sums
#   scripts/package-manifests.sh 1.0.0 /tmp/sums packaging/out
#
# Writes scoop/cxpm.json, winget/<version>/*.yaml, homebrew/cxpm.rb and
# aur/{PKGBUILD,cxpm.sh}, ready to submit (by the owner) to each place.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
version=${1:?version, e.g. 1.0.0}
sums=${2:?folder with the release .sha256 files}
out=${3:?output folder}

sha() { # $1: release file name
  local f="$sums/$1.sha256"
  [ -f "$f" ] || { echo "missing $f" >&2; exit 1; }
  cut -d' ' -f1 <"$f" | tr 'A-F' 'a-f'
}
win=$(sha cxpm-x86_64-pc-windows-msvc.zip)
fill() { # $1: template, $2: output
  mkdir -p "$(dirname "$2")"
  sed -e "s/@VERSION@/$version/g" \
      -e "s/@SHA_WINDOWS@/$win/g" \
      -e "s/@SHA_WINDOWS_UPPER@/$(echo "$win" | tr 'a-f' 'A-F')/g" \
      -e "s/@SHA_LINUX@/$(sha cxpm-x86_64-unknown-linux-musl.tar.gz)/g" \
      -e "s/@SHA_MACOS_ARM@/$(sha cxpm-aarch64-apple-darwin.tar.gz)/g" \
      -e "s/@SHA_MACOS_INTEL@/$(sha cxpm-x86_64-apple-darwin.tar.gz)/g" \
      "$root/packaging/templates/$1" >"$2"
}
fill scoop-cxpm.json "$out/scoop/cxpm.json"
for f in cxpm-dev.cxpm.yaml cxpm-dev.cxpm.installer.yaml cxpm-dev.cxpm.locale.en-US.yaml; do
  fill "winget-$f" "$out/winget/$version/$f"
done
fill homebrew-cxpm.rb "$out/homebrew/cxpm.rb"
fill aur-PKGBUILD "$out/aur/PKGBUILD"
cp "$root/packaging/templates/aur-cxpm.sh" "$out/aur/cxpm.sh"
if grep -rn '@[A-Z_]*@' "$out"; then echo "placeholders left" >&2; exit 1; fi
echo "manifests for $version in $out"
