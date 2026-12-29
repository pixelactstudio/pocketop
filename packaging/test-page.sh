#!/usr/bin/env bash
# Checks that the page of `pocketop web` is inside a program: packaging/test-page.sh <program>
# Without the page the program still builds, so nothing else would notice.
set -euo pipefail

port=7690
POCKETOP_STATE=$(mktemp -d)
export POCKETOP_STATE
"$1" web --no-open --port "$port" &
server=$!
trap 'kill "$server" 2>/dev/null || true; rm -rf "$POCKETOP_STATE"' EXIT

get() {
  curl --fail --silent --show-error --compressed --retry 20 --retry-delay 1 --retry-connrefused "http://127.0.0.1:$port$1"
}
page=$(get /)
script=$(grep -o '/assets/[^"]*\.js' <<< "$page" | head -n 1)
get "$script" > /dev/null
echo "The page is inside, with $script"
