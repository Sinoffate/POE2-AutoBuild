#!/usr/bin/env bash
# Checks that a pull request's branch carries the version it will be released as, such as feature/v0.2.0-short-name.
#
# Usage: check-branch.sh <branch>
set -euo pipefail
branch=$1
last=$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=1" --jq '.[0].tag_name // ""')

[[ $branch == docs/* || $branch == chore/* ]] && exit 0
[ -n "$last" ] || { echo "No release yet, so the first one is the version in Cargo.toml."; exit 0; }
if [[ ! $branch =~ ^(feature|fix)/v([0-9]+\.[0-9]+\.[0-9]+)-[a-z0-9-]+$ ]]; then
  echo "::error::Name the branch like feature/v0.2.0-short-name or fix/v0.2.1-short-name. For changes that need no release, use docs/ or chore/."
  exit 1
fi
version=v${BASH_REMATCH[2]}
if [[ $version == "$last" || $(printf '%s\n' "$version" "$last" | sort -V | tail -1) == "$last" ]]; then
  echo "::error::$version is not newer than the last release, $last."
  exit 1
fi
echo "This will be released as $version."
