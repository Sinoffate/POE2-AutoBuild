#!/usr/bin/env bash
# Measures the app's speed on Linux, on a screen that is not shown. docs/SPEED.md has the results and explains them.
# It uses a made-up home folder, and keeps the app offline so that the network does not change the results.
#
# Needs: Xvfb, xfwm4 and xdotool. Usage: tools/measure.sh
set -euo pipefail
cd "$(dirname "$0")/.."
home=$(mktemp -d)
pids=()
cargo build --release --locked
cargo test --release --locked -p poe2-autobuild --no-run
# Nothing listens there, so every connection fails at once.
export HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9
unset NO_PROXY no_proxy https_proxy all_proxy
trap 'kill "${pids[@]}" 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$home"' EXIT

AUTOBUILD_HOME=$home cargo test --release --locked -p poe2-autobuild speed -- --ignored --nocapture | grep -E '^(\||Read|Work|$)'

app=${CARGO_TARGET_DIR:-target}/release/poe2-autobuild
Xvfb -displayfd 3 -screen 0 2560x1440x24 3>"$home/display" 2>/dev/null &
pids+=($!)
until [ -s "$home/display" ]; do sleep 0.1; done
DISPLAY=:$(cat "$home/display")
export DISPLAY
xfwm4 --compositor=off >/dev/null 2>&1 &
pids+=($!)
sleep 2

# Processor time the app has used, in milliseconds.
used() { awk -v hz="$(getconf CLK_TCK)" '{ print ($14 + $15) * 1000 / hz }' "/proc/$pid/stat"; }
during() {
  local before
  before=$(used)
  "$@"
  echo $(($(used) - before))
}
move() { for i in $(seq 100); do xdotool mousemove $((900 + i * 3)) 600; sleep 0.02; done; }
step() { cat "$home/next-line.txt" >> "$home/Client.txt"; sleep 4; }

echo
echo "| The app running | Guide alone | With the overlay |"
echo "| --- | --- | --- |"
declare -A n
for overlay in false true; do
  echo "{\"settings\":{\"log\":\"$home/Client.txt\",\"overlay\":$overlay,\"placement\":{\"scale\":0.1}}}" > "$home/poe2-autobuild/state.json"
  start=$(date +%s%N)
  AUTOBUILD_HOME=$home "$app" 2>/dev/null &
  pid=$!
  pids+=("$pid")
  until xdotool search --onlyvisible --name '^POE2 AutoBuild$' >/dev/null 2>&1; do sleep 0.01; done
  n[start,$overlay]=$((($(date +%s%N) - start) / 1000000))
  sleep 7
  n[idle,$overlay]=$(during sleep 15)
  n[memory,$overlay]=$(awk '/^RssAnon/ { print int($2 / 1024) }' "/proc/$pid/status")
  n[move,$overlay]=$(during move)
  xdotool mousemove 5 1430
  sleep 1
  n[step,$overlay]=$(during step)
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  # Take the added line out again.
  truncate -s -"$(stat -c %s "$home/next-line.txt")" "$home/Client.txt"
done
row() { echo "| $1 | ${n[$2,false]} $3 | ${n[$2,true]} $3 |"; }
row "Time to the first window" start ms
row "Processor time in 15 seconds while nothing happens" idle ms
row "Memory of its own" memory MB
row "Processor time for 100 pointer moves over the guide" move ms
row "Processor time when the next step changes" step ms
