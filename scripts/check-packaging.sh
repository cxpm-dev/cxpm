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
# Each winget file names its schema, in the version it declares.
for f in "$work"/out/winget/9.8.7/*.yaml; do
  kind=$(sed -n 's/^ManifestType: //p' "$f")
  schema=$(sed -n 's/^ManifestVersion: //p' "$f")
  grep -qF "\$schema=https://aka.ms/winget-manifest.$kind.$schema.schema.json" "$f" || { echo "$f: wrong schema line" >&2; exit 1; }
done
grep -q 'version "9.8.7"' "$work/out/homebrew/cxpm.rb"
if command -v ruby >/dev/null; then
  ruby -c "$work/out/homebrew/cxpm.rb" >/dev/null
  # winget rejects YAML that doesn't parse (an unquoted ": " in a value).
  ruby -ryaml -e 'ARGV.each { |f| d = YAML.load_file(f); raise "#{f}: not a mapping" unless d.is_a?(Hash) && d["PackageVersion"] == "9.8.7" }' \
    "$work"/out/winget/9.8.7/*.yaml
fi
bash -n "$work/out/aur/PKGBUILD"
grep -q '^pkgver=9.8.7$' "$work/out/aur/PKGBUILD"
echo "ok       packaging manifests"
# The release workflow takes its notes from CHANGELOG.md.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
"$root/scripts/release-notes.sh" "$version" >/dev/null
echo "ok       release notes for $version"
# changed-recipes.sh: recipes a branch touches (the registry workflow on PRs).
repo="$work/changed"
mkdir -p "$repo/scripts" "$repo/registry/index" "$repo/registry/tests"
cp "$root/scripts/changed-recipes.sh" "$repo/scripts/"
cd "$repo"
git init -q -b main && git config user.email t@example.com && git config user.name t
for n in fmt glm zlib; do echo "name = \"$n\"" >"registry/index/$n.toml"; done
printf 'fmt/ fmt\nglm/ glm\n' >registry/index/headers.txt
git add -A && git commit -qm base
git checkout -qb change
echo "# edited" >>registry/index/fmt.toml
echo "int main() {}" >registry/tests/zlib.cpp
printf 'fmt/ fmt\nglm/ glm\nzlib.h zlib\n# comment\n' >registry/index/headers.txt
git add -A && git commit -qm change
got=$(scripts/changed-recipes.sh main)
[ "$got" = "fmt zlib" ] || { echo "changed-recipes.sh: got '$got'"; exit 1; }
cd "$root"
echo "ok       changed-recipes.sh"
