#!/usr/bin/env bash
# Collects what things cost from poe.ninja, for the current league, in one small file that the app loads. poe.ninja asks
# that apps do not contact it from every player's computer: https://poe.ninja/docs/api
#
# The file has the league, when it was made, how many Exalted Orbs a Divine Orb costs, and two lists. All prices are in
# Exalted Orbs:
#   uniques: name, base, price, how many are listed
#   other:   name, kind, price
#
# Usage: prices.sh <file>
set -euo pipefail
api=https://poe.ninja/poe2/api/economy
out=$1
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

get() { # <address> <file>
  curl --fail --silent --show-error --compressed --proto =https --max-time 20 --max-filesize 10000000 --retry 2 \
    --user-agent "POE2-AutoBuild/prices (contact: https://github.com/Sinoffate/POE2-AutoBuild)" --output "$2" "$1"
}

get "$api/leagues" "$tmp/leagues"
league=$(jq -er '.[0].id | strings' "$tmp/leagues")
coded=$(jq -rn --arg l "$league" '$l | @uri')

# Each list comes with its own rates. Its prices are in the currency it calls primary.
exalted='def exalted: .core as $c | (($c.rates // {}) + {($c.primary): 1}).exalted // error("no rate for Exalted Orbs");
  def short: if . >= 100 then round elif . >= 1 then (. * 100 | round) / 100 else (. * 10000 | round) / 10000 end;
  def priced: select((.name | type) == "string" and (.primaryValue | type) == "number" and .primaryValue > 0);'

# Currency, then the lists that have what else is used to craft: omens are listed under Ritual, bones under Abyss, liquid emotions under
# Delirium and catalysts under Breach.
for type in Currency Essences Runes SoulCores Ritual Abyss Delirium Breach; do
  get "$api/exchange/current/overview?league=$coded&type=$type" "$tmp/list"
  jq -c "$exalted"' exalted as $rate | (.items | map({(.id): .}) | add // {}) as $items
    | .lines[] | . + {name: $items[.id].name} | priced | [.name, $type, (.primaryValue * $rate | short)]' \
    --arg type "$type" "$tmp/list" >>"$tmp/other"
  if [[ $type == Currency ]]; then
    divine=$(jq -e "$exalted"' exalted as $e | (.core.rates + {(.core.primary): 1}).divine | numbers | $e / . | short' "$tmp/list")
  fi
done
for type in UniqueWeapons UniqueArmours UniqueAccessories UniqueJewels UniqueFlasks UniqueCharms; do
  get "$api/stash/current/item/overview?league=$coded&type=$type" "$tmp/list"
  # A corrupted one can cost far more or less than the one a build asks for.
  jq -c "$exalted"' exalted as $rate | .lines[] | select(.corrupted != true) | priced
    | [.name, .baseType // "", (.primaryValue * $rate | short), .listingCount // 0]' "$tmp/list" >>"$tmp/uniques"
done

mkdir -p "$(dirname "$out")"
jq -cn --arg league "$league" --argjson divine "$divine" --slurpfile uniques "$tmp/uniques" --slurpfile other "$tmp/other" \
  '{league: $league, at: (now | floor), divine: $divine, uniques: $uniques, other: $other}' >"$out"
echo "$league: $(jq '.uniques | length' "$out") uniques and $(jq '.other | length' "$out") other things, $(wc -c <"$out") bytes."
