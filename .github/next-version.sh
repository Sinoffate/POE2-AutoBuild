#!/usr/bin/env bash
# Works out the next version from the pull requests merged since the last release, and writes the release notes.
# Only two kinds of branch make a release: one for a version that ends in .0, such as feature/v0.2.0-short-name, and
# hotfix/v0.1.1-short-name for a major bug or security problem. The version in the name is used, or the next free one if
# it is taken. Everything else that players notice, such as fix/v0.1.1-short-name, waits for the next release and is
# listed in its notes. docs/…, chore/… and dependabot/… are left out of the notes, because the app shows those to players.
# Prints the version, or nothing when no release is needed.
# The first release of a repository only starts by hand. It has the version in Cargo.toml and the notes in first-release.md,
# because the pull requests before it are not in this repository.
#
# Usage: next-version.sh <commit> <notes file> [major|minor|patch]
set -euo pipefail
sha=$1 notes=$2 bump=${3:-}
repo="repos/$GITHUB_REPOSITORY"

last=$(gh api "$repo/releases?per_page=100" --jq '[.[] | select(.draft or .prerelease | not) | .tag_name | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$"))] | max_by(ltrimstr("v") | split(".") | map(tonumber)) // ""')
if [ -z "$last" ]; then
  cp .github/first-release.md "$notes"
  [ -z "$bump" ] || sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1
  exit 0
fi
commits=$(git rev-list "$last..$sha")
# A pull request that came in as part of another one is merged too, but GitHub does not name it for any commit. Its last
# commit tells that it is in this release.
closed=$(gh api "$repo/pulls?state=closed&base=main&sort=updated&direction=desc&per_page=100" --jq '.[] | select(.merged_at) | [.head.sha, .number, .head.ref, .title] | @tsv')

: >"$notes"
seen=" " rank=0 named=${last#v}
for c in $commits; do
  # On its own line, so that a failed request stops the release instead of looking like a commit with no pull request.
  prs=$(gh api "$repo/commits/$c/pulls" --jq '.[] | select(.merged_at and .base.ref == "main") | [.number, .head.ref, .title] | @tsv')
  prs+=$'\n'$(sed -n "s/^$c\t//p" <<<"$closed")
  while IFS=$'\t' read -r number branch title; do
    [[ -z $number || $seen == *" $number "* ]] && continue
    seen+="$number "
    [[ $branch == docs/* || $branch == chore/* || $branch == dependabot/* ]] && continue
    echo "- $title (#$number)" >>"$notes"
    if [[ $branch =~ ^[a-z]+/v([0-9]+\.[0-9]+\.0)- ]]; then
      r=2
    elif [[ $branch =~ ^hotfix/v([0-9]+\.[0-9]+\.[0-9]+)- ]]; then
      r=1
    else
      continue
    fi
    ((r > rank)) && rank=$r
    named=$(printf '%s\n' "$named" "${BASH_REMATCH[1]}" | sort -V | tail -1)
  done <<<"$prs"
done
[ -s "$notes" ] || echo "- Small changes" >"$notes"

case $bump in major) rank=3 ;; minor) rank=2 ;; patch) rank=1 ;; esac
if ((rank == 0)); then exit 0; fi
if [[ -z $bump && $named != "${last#v}" ]]; then
  echo "$named"
  exit 0
fi
IFS=. read -r a b c <<<"${last#v}"
case $rank in
  3) echo "$((a + 1)).0.0" ;;
  2) echo "$a.$((b + 1)).0" ;;
  1) echo "$a.$b.$((c + 1))" ;;
esac
