#!/usr/bin/env bash
# Assemble cxpm.dev into a folder: the page, llms.txt, and the install scripts
# (served as https://cxpm.dev/install.sh and /install.ps1).
#   scripts/build-site.sh [out-dir]   (default: target/site)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/target/site}
rm -rf "$out"
mkdir -p "$out"
cp "$root/site/index.html" "$root/site/llms.txt" "$out/"
cp "$root/install.sh" "$root/install.ps1" "$out/"
# Plain text, so `irm ... | iex` gets a string and browsers show the script.
cat >"$out/_headers" <<'H'
/install.sh
  Content-Type: text/plain; charset=utf-8
/install.ps1
  Content-Type: text/plain; charset=utf-8
/llms.txt
  Content-Type: text/plain; charset=utf-8
H
echo "$out"
