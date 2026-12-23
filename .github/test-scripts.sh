#!/usr/bin/env bash
# Tests the scripts that pick a release's version, with made-up answers from GitHub and a made-up repository.
#
# Usage: test-scripts.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin" "$tmp/api" "$tmp/repo"
export GITHUB_REPOSITORY=a/b API=$tmp/api PATH=$tmp/bin:$PATH

# Answers `gh api <address> --jq <filter>` from the files in $API, and fails when there is none, as GitHub can.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
[[ $1 == api && $3 == --jq ]] || { echo "unexpected: gh $*" >&2; exit 2; }
file=$API/$(tr '/?' '__' <<<"${2#repos/a/b/}")
[ -f "$file" ] || { echo "gh: HTTP 502" >&2; exit 1; }
jq -r "$4" "$file"
GH
chmod +x "$tmp/bin/gh"

cd "$tmp/repo"
git init -q
git config user.name test
git config user.email test@example.com
git config commit.gpgsign false
printf '[workspace.package]\nversion = "0.1.0"\n' >Cargo.toml
git add .
failed=0
check() { # <what> <expected> <actual>
  if [[ $2 == "$3" ]]; then echo "ok: $1"; else echo "FAILED: $1: expected '$2', got '$3'"; failed=1; fi
}
releases() { # <tag>...
  printf '%s\n' "$@" | jq -R 'select(. != "") | {tag_name: ., draft: false, prerelease: false}' | jq -s . | tee "$API/releases_per_page=100" >"$API/releases_per_page=1"
}
merge() { # <branch> <title>: a commit on main that came from a merged pull request
  git commit -q --allow-empty -m "$2"
  n=$((n + 1))
  jq -n --arg b "$1" --arg t "$2" --argjson n $n '[{number: $n, title: $t, merged_at: "2026-01-01", base: {ref: "main"}, head: {ref: $b}}]' >"$API/commits_$(git rev-parse HEAD)_pulls"
}
n=0
next() { "$here/next-version.sh" "$(git rev-parse HEAD)" "$tmp/notes" "${1:-}" 2>/dev/null || echo "stopped"; }
branch() { if "$here/check-branch.sh" "$1" >/dev/null 2>&1; then echo yes; else echo no; fi; }

releases ""
merge feature/first "First"
check "the first release is the version in Cargo.toml" 0.1.0 "$(next)"
check "any branch is fine before the first release" yes "$(branch feature/first)"

git tag v0.9.0
releases v0.9.0 v0.2.0 other
merge docs/readme "Readme"
merge chore/tests "Tests"
check "documents and chores make no release" "" "$(next)"
check "a release can still be asked for" 0.9.1 "$(next patch)"
check "a big one too" 1.0.0 "$(next major)"
merge fix/v0.9.1-crash "Fix a crash"
merge feature/v0.9.2-map "Zoom the map"
check "small versions make no release" "" "$(next)"
merge hotfix/v0.9.3-security "Close a hole"
check "a hotfix uses the version in its name" 0.9.3 "$(next)"
merge feature/v0.10.0-gear "Gear page"
check "the highest version wins, compared as numbers" 0.10.0 "$(next)"
merge fix/v0.9.4-typo "Fix a typo"
check "a small version after it does not stop the release" 0.10.0 "$(next)"
check "the notes list what players notice, small versions too" 5 "$(wc -l <"$tmp/notes" | tr -d ' ')"
check "the notes have the title and number" 1 "$(grep -cx -- '- Gear page (#7)' "$tmp/notes")"

git tag v0.10.0
releases v0.9.0 v0.10.0
merge feature/v0.10.0-again "Late"
check "a version that is taken is not used twice" 0.11.0 "$(next)"
git tag v0.11.0
releases v0.10.0 v0.11.0
merge hotfix/v0.11.0-late "Late again"
check "a hotfix version that ends in .0 and is taken moves on too" 0.12.0 "$(next)"
rm "$API/commits_$(git rev-parse HEAD)_pulls"
check "a failed answer from GitHub stops the release" stopped "$(next)"

releases v0.10.0
check "a newer version is accepted" yes "$(branch feature/v0.11.0-gear)"
check "a small version is accepted" yes "$(branch fix/v0.10.1-typo)"
check "a small version may be older, because it makes no release" yes "$(branch fix/v0.9.9-typo)"
check "a newer hotfix is accepted" yes "$(branch hotfix/v0.10.1-crash)"
check "an older hotfix is refused, compared as numbers" no "$(branch hotfix/v0.9.9-crash)"
check "the last version is refused" no "$(branch feature/v0.10.0-gear)"
check "an older version is refused, compared as numbers" no "$(branch feature/v0.9.0-gear)"
check "a branch with no version is refused" no "$(branch feature/gear)"
check "documents need no version" yes "$(branch docs/readme)"
check "chores need no version" yes "$(branch chore/tests)"
exit $failed
