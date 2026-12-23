#!/usr/bin/env bash
# Looks for known security problems in the libraries the app uses, and opens an issue when there are any.
# Does nothing while an issue about it is open. Needs cargo-audit.
set -euo pipefail
label=dependencies

open=$(gh api "repos/$GITHUB_REPOSITORY/issues?state=open&labels=$label&per_page=100" --jq 'map(select(.pull_request | not))[0].html_url // ""') # GitHub lists pull requests here too
if [ -n "$open" ]; then
  echo "Already reported: $open"
  exit 0
fi

# It also fails when it finds something, so the report is what counts. Without a complete one, jq stops the script.
report=$(cargo audit --json || true)
found=$(jq -er '.vulnerabilities.list | if type == "array" then "\(length)" else error("no report") end' <<<"$report")
if ((found == 0)); then
  echo "No known security problems."
  exit 0
fi

{
  echo "Libraries that the app uses have known security problems:"
  echo
  jq -r '.vulnerabilities.list[] | "- \(.package.name) \(.package.version): [\(.advisory.id)](https://rustsec.org/advisories/\(.advisory.id).html). Fixed in: \(.versions.patched | join(" or ") | if . == "" then "no version yet" else . end)."' <<<"$report"
  echo
  echo 'Often `cargo update -p <name>` is enough. Check first whether the app uses the part that is affected.'
} >issue.md
gh api "repos/$GITHUB_REPOSITORY/issues" -f title="A library the app uses has a known security problem" -f "labels[]=$label" -F body=@issue.md --jq .html_url
