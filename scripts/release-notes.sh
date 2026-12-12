#!/usr/bin/env bash
# Print the CHANGELOG.md section for a version (its "## <version>" heading up
# to the next "## "), without the heading. Fails if there is none.
#   scripts/release-notes.sh 0.9.0
set -euo pipefail
version=${1:?usage: release-notes.sh <version>}
root=$(cd "$(dirname "$0")/.." && pwd)
notes=$(awk -v v="$version" '
  /^## / { if (found) exit; if (index($0, "## " v " ") == 1 || $0 == "## " v) { found = 1; next } }
  found { print }
' "$root/CHANGELOG.md")
if [ -z "${notes//[[:space:]]/}" ]; then
  echo "CHANGELOG.md has no section for $version" >&2
  exit 1
fi
printf '%s\n' "$notes"
