#!/usr/bin/env bash
# Check that the site and docs wiki build (no mdBook warnings), every link
# inside them works, and the install commands point at cxpm.dev.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$root/scripts/build-site.sh" "$work/site" >/dev/null
for f in index.html llms.txt install.sh install.ps1 _headers docs/index.html \
         docs/library-list.html docs/how-it-works/index.html docs/print.html; do
  test -s "$work/site/$f" || { echo "missing $f"; exit 1; }
done
cmp -s "$root/install.sh" "$work/site/install.sh"
python3 -I "$root/scripts/check-links.py" "$work/site"
# Every registry library is on the list page.
for f in "$root"/registry/index/*.toml; do
  name=$(basename "$f" .toml)
  grep -q "<code>$name</code>" "$work/site/docs/library-list.html" || { echo "library list misses $name"; exit 1; }
done
for page in "$work/site/index.html" "$root/README.md" "$root/site/docs/src/install.md"; do
  grep -q 'curl -fsSL https://cxpm.dev/install.sh | sh' "$page" || { echo "$page: install.sh command"; exit 1; }
  grep -q 'irm https://cxpm.dev/install.ps1 | iex' "$page" || { echo "$page: install.ps1 command"; exit 1; }
done
grep -q 'https://cxpm.dev/install.sh' "$root/install.sh"
grep -q 'https://cxpm.dev/install.ps1' "$root/install.ps1"
grep -q '^directory = "../target/site"$' "$root/site/wrangler.toml"
echo "ok       site"
