#!/usr/bin/env bash
# Check that the site assembles and its install commands point at cxpm.dev.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$root/scripts/build-site.sh" "$work/site" >/dev/null
for f in index.html llms.txt install.sh install.ps1 _headers; do
  test -s "$work/site/$f" || { echo "missing $f"; exit 1; }
done
cmp -s "$root/install.sh" "$work/site/install.sh"
grep -q 'curl -fsSL https://cxpm.dev/install.sh | sh' "$work/site/index.html"
grep -q 'irm https://cxpm.dev/install.ps1 | iex' "$work/site/index.html"
grep -q 'https://cxpm.dev/install.sh' "$root/install.sh"
grep -q 'https://cxpm.dev/install.ps1' "$root/install.ps1"
grep -q '^directory = "../target/site"$' "$root/site/wrangler.toml"
echo "ok       site"
