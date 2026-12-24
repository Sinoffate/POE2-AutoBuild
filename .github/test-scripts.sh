#!/usr/bin/env bash
# Tests the scripts that pick a release's version and the ones that collect prices and keep a week of them, with made-up
# answers from GitHub and poe.ninja and a made-up repository.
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
mkdir .github
echo "- All of it" >.github/first-release.md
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
inside() { # <branch> <title>: a commit of a pull request that came in as part of another one
  git commit -q --allow-empty -m "$2"
  n=$((n + 1))
  echo "[]" >"$API/commits_$(git rev-parse HEAD)_pulls"
  jq --arg b "$1" --arg t "$2" --arg s "$(git rev-parse HEAD)" --argjson n $n '. + [{number: $n, title: $t, merged_at: "2026-01-01", head: {ref: $b, sha: $s}}, {number: 999, title: "Turned down", merged_at: null, head: {ref: $b, sha: $s}}]' "$closed" >"$tmp/closed"
  mv "$tmp/closed" "$closed"
}
n=0
closed="$API/pulls_state=closed&base=main&sort=updated&direction=desc&per_page=100"
echo "[]" >"$closed"
next() { "$here/next-version.sh" "$(git rev-parse HEAD)" "$tmp/notes" "${1:-}" 2>/dev/null || echo "stopped"; }
branch() { if "$here/check-branch.sh" "$1" >/dev/null 2>&1; then echo yes; else echo no; fi; }

releases ""
merge feature/first "First"
check "the first release does not start by itself" "" "$(next)"
check "started by hand, it is the version in Cargo.toml" 0.1.0 "$(next minor)"
check "and its notes are written by hand" "- All of it" "$(cat "$tmp/notes")"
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
merge dependabot/github_actions/actions-1a2b3c "Bump the actions"
check "newer actions in the workflows are left out" "0.10.0 0" "$(next) $(grep -c Bump "$tmp/notes")"

git tag v0.10.0
releases v0.9.0 v0.10.0
merge feature/v0.10.0-again "Late"
check "a version that is taken is not used twice" 0.11.0 "$(next)"
git tag v0.11.0
releases v0.10.0 v0.11.0
merge hotfix/v0.11.0-late "Late again"
check "a hotfix version that ends in .0 and is taken moves on too" 0.12.0 "$(next)"
git tag v0.12.0
releases v0.11.0 v0.12.0
inside feature/v0.13.0-inside "Came in with another"
merge feature/v0.14.0-outside "Brought another"
check "a pull request inside another one is in the notes too" "0.14.0 - Brought another (#13) - Came in with another (#12)" "$(next) $(paste -sd' ' "$tmp/notes")"
inside feature/v0.15.0-higher "Higher"
check "and its version counts" 0.15.0 "$(next)"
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
check "newer actions need none either" yes "$(branch dependabot/github_actions/actions-1a2b3c)"

# Answers `curl ... --output <file> <address>` from the files in $API.
cat >"$tmp/bin/curl" <<'CURL'
#!/usr/bin/env bash
file=$API/${*: -1:1}
file=$API/$(sed 's/.*[/=]//' <<<"$file")
[ -f "$file" ] || { echo "curl: 502" >&2; exit 22; }
cp "$file" "${*: -2:1}"
CURL
chmod +x "$tmp/bin/curl"
core='"core": {"primary": "divine", "rates": {"exalted": 300, "chaos": 25}}'
echo '[{"id": "New League"}, {"id": "Standard"}]' >"$API/leagues"
for type in Essences Runes SoulCores Ritual Abyss Delirium Breach UniqueArmours UniqueAccessories UniqueJewels UniqueFlasks UniqueCharms; do
  echo "{$core, \"items\": [], \"lines\": []}" >"$API/$type"
done
echo "{$core, \"items\": [{\"id\": \"ex\", \"name\": \"Exalted Orb\"}], \"lines\": [{\"id\": \"ex\", \"primaryValue\": 0.0033333}, {\"id\": \"unnamed\", \"primaryValue\": 1}]}" >"$API/Currency"
echo "{$core, \"lines\": [{\"name\": \"A\", \"baseType\": \"B\", \"primaryValue\": 2, \"listingCount\": 7}, {\"name\": \"A\", \"baseType\": \"B\", \"primaryValue\": 9, \"corrupted\": true}]}" >"$API/UniqueWeapons"
prices() { "$here/prices.sh" "$tmp/prices" >/dev/null 2>&1 && jq -c "$1" "$tmp/prices" || echo "stopped"; }
check "prices are for the first league" '"New League"' "$(prices .league)"
check "a Divine Orb in Exalted Orbs" 300 "$(prices .divine)"
check "currency has its name, and nothing without one is kept" '[["Exalted Orb","Currency",1]]' "$(prices .other)"
check "uniques are in Exalted Orbs, without corrupted ones" '[["A","B",600,7]]' "$(prices .uniques)"
sed -i 's/"divine", "rates": {"exalted": 300, "chaos": 25}/"exalted", "rates": {"divine": 0.005}/' "$API"/*
check "another main currency gives the same kind of prices" '[200,2]' "$(prices '[.divine, .uniques[0][2]]')"
rm "$API/Runes"
check "a list that does not arrive stops the prices" stopped "$(prices .league)"

mkdir "$tmp/week"
day() { # <seconds since 1970> <league>: new prices come in, and the kept days and what the week starts with are said
  echo "{\"league\": \"$2\", \"at\": $1}" >"$tmp/week/prices.json"
  "$here/price-days.sh" "$tmp/week" >/dev/null 2>&1 || { echo "stopped"; return; }
  echo "$(find "$tmp/week/days" -type f | wc -l | tr -d ' ') $([ -e "$tmp/week/week.json" ] && jq .at "$tmp/week/week.json" || echo none)"
}
start=1798070400 # December 24, 2026, 00:00 UTC
hours() { echo $((start + $1 * 3600)); }
check "the first day has nothing to compare with" "1 none" "$(day "$(hours 1)" A)"
check "later prices of a day do not replace its first ones" "1 none $(hours 1)" "$(day "$(hours 19)" A) $(jq .at "$tmp/week/days/2026-12-24.json")"
check "the newest prices stay as they came" "$(hours 19)" "$(jq .at "$tmp/week/prices.json")"
check "the next day is compared with the first" "2 $(hours 1)" "$(day "$(hours 25)" A)"
for n in 2 3 4 5 6; do day "$(hours $((n * 24 + 1)))" A >/dev/null; done
check "a week later it is still the first" "8 $(hours 1)" "$(day "$(hours $((7 * 24 + 19)))" A)"
check "after that the oldest day goes" "8 $(hours 25)" "$(day "$(hours $((8 * 24 + 1)))" A)"
check "a new league has nothing to compare with, also on the day it starts" "8 none B" "$(day "$(hours $((8 * 24 + 7)))" B) $(jq -r .league "$tmp/week/days/2027-01-01.json")"
check "and starts with its own first day" "8 $(hours $((8 * 24 + 7)))" "$(day "$(hours $((9 * 24 + 1)))" B)"
echo "not json" >"$tmp/week/days/2027-01-01.json"
check "a day that cannot be read is passed over" "8 none" "$(day "$(hours $((9 * 24 + 7)))" B)"
check "days without prices leave a gap" "2 $(hours $((9 * 24 + 1)))" "$(day "$(hours $((16 * 24 + 1)))" B)"
echo "{}" >"$tmp/week/prices.json"
check "prices that are not right stop it" no "$("$here/price-days.sh" "$tmp/week" >/dev/null 2>&1 && echo yes || echo no)"
exit $failed
