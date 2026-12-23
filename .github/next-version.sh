#!/usr/bin/env bash
# Works out the next version from the pull requests merged since the last release, and writes the release notes.
# The branch name decides: major/… is a major version, feature/… a minor one, docs/… and chore/… need no release,
# and anything else is a patch. Prints the version, or nothing when no release is needed.
#
# Usage: next-version.sh <commit> <notes file> [major|minor|patch]
set -euo pipefail
sha=$1 notes=$2 bump=${3:-}
repo="repos/$GITHUB_REPOSITORY"

last=$(gh api "$repo/releases?per_page=100" --jq '[.[] | select(.draft or .prerelease | not) | .tag_name | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$"))] | max_by(ltrimstr("v") | split(".") | map(tonumber)) // ""')
if [ -n "$last" ]; then
  commits=$(git rev-list "$last..$sha")
else
  commits=$(git rev-list "$sha")
fi

: >"$notes"
seen=" " rank=0
for c in $commits; do
  while IFS=$'\t' read -r number branch title; do
    [[ -z $number || $seen == *" $number "* ]] && continue
    seen+="$number "
    case $branch in
      major/*) r=3 ;;
      feature/*) r=2 ;;
      docs/* | chore/*) r=0 ;;
      *) r=1 ;;
    esac
    ((r > rank)) && rank=$r
    echo "- $title (#$number)" >>"$notes"
  done < <(gh api "$repo/commits/$c/pulls" --jq '.[] | select(.merged_at and .base.ref == "main") | [.number, .head.ref, .title] | @tsv')
done
[ -s "$notes" ] || echo "- Small changes" >"$notes"

case $bump in major) rank=3 ;; minor) rank=2 ;; patch) rank=1 ;; esac
if ((rank == 0)); then exit 0; fi
if [ -z "$last" ]; then
  sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1
  exit 0
fi
IFS=. read -r a b c <<<"${last#v}"
case $rank in
  3) echo "$((a + 1)).0.0" ;;
  2) echo "$a.$((b + 1)).0" ;;
  1) echo "$a.$b.$((c + 1))" ;;
esac
