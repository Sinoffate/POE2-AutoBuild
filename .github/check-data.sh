#!/usr/bin/env bash
# Compares the game data with the newest version of Path of Building, and opens an issue when it is out of date.
# Does nothing while an issue about it is open.
set -euo pipefail
repo=https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2
label=game-data

open=$(gh api "repos/$GITHUB_REPOSITORY/issues?state=open&labels=$label&per_page=1" --jq '.[0].html_url // ""')
if [ -n "$open" ]; then
  echo "Already reported: $open"
  exit 0
fi

# Building the tool takes a while, so first see whether anything it reads has changed at all.
ours=$(jq -r .commit core/data/source.json)
folders=$(mktemp -d)
git init --quiet "$folders"
git -C "$folders" fetch --quiet --depth=1 --filter=blob:none "$repo" "$ours"
before=$(git -C "$folders" rev-parse FETCH_HEAD:src/Data FETCH_HEAD:src/TreeData FETCH_HEAD:src/GameVersions.lua)
git -C "$folders" fetch --quiet --depth=1 --filter=blob:none "$repo" dev
after=$(git -C "$folders" rev-parse FETCH_HEAD:src/Data FETCH_HEAD:src/TreeData FETCH_HEAD:src/GameVersions.lua)
newest=$(git -C "$folders" rev-parse FETCH_HEAD)
if [ "$before" = "$after" ]; then
  echo "Path of Building's data has not changed since $ours."
  exit 0
fi

cargo build --quiet --locked -p game-data
code=0
changes=$(target/debug/game-data --check "$newest") || code=$?
if ((code == 0)); then
  echo "Path of Building's data changed, but nothing that we use."
  exit 0
elif ((code != 3)); then
  echo "$changes"
  echo "::error::The data could not be compared. Path of Building may have changed its files."
  exit 1
fi

{
  echo "Path of Building has newer game data than the app."
  echo
  echo '```'
  echo "${changes//\`/}" # so that no name can end the block
  echo '```'
  echo
  echo "To bring it up to date, run this on a new branch and open a pull request:"
  echo
  echo '```'
  echo "cargo run -p game-data -- $newest"
  echo '```'
  echo
  echo "If this is a new game patch, also check core/data/bosses.json and core/data/route/ by hand. All of them have their sources."
} >issue.md
gh api "repos/$GITHUB_REPOSITORY/issues" -f title="The game data is out of date" -f "labels[]=$label" -F body=@issue.md --jq .html_url
