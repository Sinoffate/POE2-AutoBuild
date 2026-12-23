#!/usr/bin/env bash
# Opens an issue when there is a newer release of Path of Building than the one the app calculates damage with.
# Saves from a newer release can hold other numbers, and then the app shows no damage.
# Does nothing while an issue about it is open. With --print it only says what it found.
set -euo pipefail
repo=https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2
label=engine

ours=$(cut -d' ' -f1 engine/pob-version.txt)
# This is the file its own updater reads. The repository's tags also hold versions for the first game.
manifest=$(curl -fsS --retry 3 "${repo/github.com/raw.githubusercontent.com}/master/manifest.xml")
newest=v$(sed -nE 's/.*<Version number="([0-9.]+)".*/\1/p' <<<"$manifest")
[ "$newest" != v ] || { echo "::error::Path of Building's manifest.xml has changed."; exit 1; }
echo "The app has $ours, and the newest release is $newest."
[ "$ours" != "$newest" ] && [ "${1:-}" != --print ] || exit 0

open=$(gh api "repos/$GITHUB_REPOSITORY/issues?state=open&labels=$label&per_page=1" --jq '.[0].html_url // ""')
if [ -n "$open" ]; then
  echo "Already reported: $open"
  exit 0
fi
{
  echo "The app works out damage with Path of Building $ours. The newest release is $newest."
  echo
  echo "Run this on a new branch, then the tests, and open a pull request:"
  echo
  echo '```'
  echo "cargo run -p game-data -- --engine $newest"
  echo "cargo test --release -p engine -- --include-ignored"
  echo '```'
} >issue.md
gh api "repos/$GITHUB_REPOSITORY/issues" -f title="Path of Building $newest is out" -f "labels[]=$label" -F body=@issue.md --jq .html_url
