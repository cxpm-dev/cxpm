#!/usr/bin/env bash
# How many people use cxpm: release downloads (what install.sh, install.ps1,
# Homebrew and Scoop fetch), plus the last 14 days of repo visits and clones
# (needs push access). Stars are shown last: they say little about use.
#   scripts/stats.sh
set -euo pipefail
repo=cxpm-dev/cxpm
echo "Downloads per release:"
gh api --paginate "repos/$repo/releases" \
  --jq '.[] | "  \(.tag_name)\t\([.assets[].download_count] | add // 0)"'
gh api --paginate "repos/$repo/releases" --jq '[.[].assets[].download_count] | add // 0' |
  awk '{ t += $1 } END { print "  total\t" t }'
gh api "repos/$repo/traffic/views" --jq '"Visits (14 days): \(.count), from \(.uniques) people"'
gh api "repos/$repo/traffic/clones" --jq '"Clones (14 days): \(.count), from \(.uniques) people"'
gh api "repos/$repo/traffic/popular/referrers" --jq '"Coming from: " + ([.[] | "\(.referrer) (\(.uniques))"] | join(", "))'
gh api "repos/$repo" --jq '"Open issues: \(.open_issues_count)   Stars: \(.stargazers_count)"'
