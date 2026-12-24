#!/usr/bin/env bash
# Makes core/data/currency-names.json: the names of currency, runes and so on in the other languages of the game, for
# everything that has a price. Run it by hand when a patch adds some. It asks poe2db.tw for 30 pages, one each second.
#
# Usage: currency-names.sh <prices.json> <patch> <file>
set -euo pipefail
prices=$1 patch=$2 out=$3
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Prints the address and the name of each thing on the three pages, without the pictures, which have the same address.
names() { # <language>
  for page in Stackable_Currency Augment Omen; do
    curl --fail --silent --show-error --compressed --proto =https --max-time 30 --retry 2 \
      --user-agent "POE2-AutoBuild/names (contact: https://github.com/Sinoffate/POE2-AutoBuild)" "https://poe2db.tw/$1/$page"
    sleep 1
  done | grep -oP '<a class="[^"]*"[^>]*? href="[^"/?#]+"[^>]*>(<img[^>]*>)?[^<]+(?=</a>)' |
    sed -E "s/^.* href=\"([^\"]+)\"[^>]*>(<img[^>]*>)?/\1\t/; s/&#0?39;|&rsquo;|’/'/g; s/&amp;/\&/g; s/\xc2\xa0/ /g" |
    jq -Rn '[inputs | split("\t") | {(.[0]): (.[1] | gsub("^\\s+|\\s+$"; ""))}] | reverse | add'
}

names us >"$tmp/us"
for language in de fr sp pt ru tr kr jp th; do
  names "$language" >"$tmp/$language"
done
# A name that stands for two things is left out, because it would give the price of the wrong one.
jq -n --arg patch "$patch" --arg day "$(date -u +%F)" --slurpfile prices "$prices" --slurpfile us "$tmp/us" \
  --slurpfile other <(cat "$tmp"/{de,fr,sp,pt,ru,tr,kr,jp,th}) '
  ($us[0] | with_entries({key: .value, value: .key})) as $address
  | [$prices[0].other[][0] as $name | $other[] | {$name, said: .[$address[$name] // ""]} | select(.said and .said != .name)]
  | unique | group_by(.said) | map(select(length == 1)[0]) | group_by(.name)
  | {patch: $patch, checked: $day, source: "https://poe2db.tw", names: (map({(.[0].name): map(.said)}) | add)}' |
  jq -c . | sed 's/\],"/],\n"/g; s/"names":{/&\n/' >"$out"
echo "$(jq '.names | length' "$out") of $(jq '.other | length' "$prices") things, $(wc -c <"$out") bytes."
