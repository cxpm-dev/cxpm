#!/usr/bin/env bash
# Assemble cxpm.dev into a folder: the landing page, llms.txt, the install
# scripts (https://cxpm.dev/install.sh, /install.ps1) and the docs wiki
# (site/docs, built with mdBook into /docs/).
#   scripts/build-site.sh [out-dir]   (default: target/site)
# Uses `mdbook` from PATH, else downloads a pinned release (Linux x86_64) into
# target/tools.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/target/site}
mdbook_version=0.5.4
mdbook_sha256=5222beabd3e37dc5be0d18ff99b79058469354db5c220153a1b92db5ba12be89

mdbook=$(command -v mdbook || true)
if [ -z "$mdbook" ]; then
  tools=$root/target/tools/mdbook-$mdbook_version
  mdbook=$tools/mdbook
  if [ ! -x "$mdbook" ]; then
    [ "$(uname -sm)" = "Linux x86_64" ] || {
      echo "install mdbook $mdbook_version (cargo install mdbook) and run again" >&2
      exit 1
    }
    mkdir -p "$tools"
    archive=$tools/mdbook.tar.gz
    curl -fsSL --retry 3 -o "$archive" \
      "https://github.com/rust-lang/mdBook/releases/download/v$mdbook_version/mdbook-v$mdbook_version-x86_64-unknown-linux-musl.tar.gz"
    echo "$mdbook_sha256  $archive" | sha256sum -c --quiet
    tar xzf "$archive" -C "$tools"
    rm "$archive"
  fi
fi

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

python3 -I "$root/scripts/library-list.py" "$root/site/docs/src/library-list.md"
"$mdbook" build "$root/site/docs" --dest-dir "$out/docs" >/dev/null 2>"$out.mdbook.log" || {
  cat "$out.mdbook.log" >&2
  exit 1
}
if grep -q "WARN\|ERROR" "$out.mdbook.log"; then
  cat "$out.mdbook.log" >&2
  rm -f "$out.mdbook.log"
  exit 1
fi
rm -f "$out.mdbook.log"
echo "$out"
