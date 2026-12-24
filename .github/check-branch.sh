#!/usr/bin/env bash
# Checks that a pull request's branch carries a version, such as feature/v0.2.0-short-name. One that makes a release has
# to be newer than the last release. See next-version.sh for which ones do.
#
# Usage: check-branch.sh <branch>
set -euo pipefail
branch=$1
last=$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=1" --jq '.[0].tag_name // ""')

[[ $branch == docs/* || $branch == chore/* || $branch == dependabot/* ]] && exit 0
[ -n "$last" ] || { echo "No release yet, so the first one is the version in Cargo.toml."; exit 0; }
if [[ ! $branch =~ ^(feature|fix|hotfix)/v([0-9]+\.[0-9]+\.[0-9]+)-[a-z0-9-]+$ ]]; then
  echo "::error::Name the branch like feature/v0.2.0-short-name or fix/v0.2.1-short-name. For changes that players do not notice, use docs/ or chore/."
  exit 1
fi
version=v${BASH_REMATCH[2]}
if [[ ${BASH_REMATCH[1]} != hotfix && $version != *.0 ]]; then
  echo "This makes no release of its own. It reaches players with the next one."
  exit 0
fi
if [[ $version == "$last" || $(printf '%s\n' "$version" "$last" | sort -V | tail -1) == "$last" ]]; then
  echo "::error::$version is not newer than the last release, $last."
  exit 1
fi
echo "This will be released as $version."
