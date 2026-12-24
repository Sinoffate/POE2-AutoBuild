#!/usr/bin/env bash
# Keeps the first prices of each day for a week, so that the app can say what got cheaper or dearer. Run it after prices.sh,
# in the folder of the prices branch, which then has:
#   prices.json             the newest prices, made by prices.sh. Every released app loads this one.
#   days/<year-month-day>.json  the first prices of a day, for today and the 7 days before it
#   week.json               the oldest of those days that is for the same league. It is missing until there is a day before today.
#
# Usage: price-days.sh <folder>
set -euo pipefail
cd "$1"
read -r today first < <(jq -r '[.at, .at - 7 * 86400] | map(strftime("%Y-%m-%d")) | join(" ")' prices.json)
league=$(jq -er '.league | strings' prices.json)
same_league() { jq -e --arg l "$league" '.league == $l' "$1" >/dev/null 2>&1; }

mkdir -p days
# On the day that a league starts, the first prices can still be for the one before.
same_league "days/$today.json" || cp prices.json "days/$today.json"
rm -f week.json
for file in days/*.json; do
  day=$(basename "$file" .json)
  if [[ $day < $first ]]; then
    rm "$file"
  elif [[ $day < $today && ! -e week.json ]] && same_league "$file"; then
    cp "$file" week.json
  fi
done
echo "$(find days -name '*.json' | wc -l | tr -d ' ') days are kept. The week starts with $([ -e week.json ] && jq -r '.at | todate' week.json || echo "no day yet")."
