#!/bin/sh
# Records docs/images/demo.gif: the interface with the invented machine of
# apps/agent/crates/tui/examples/demo, in a container, so that nothing of this computer can show up.
# Needs Docker, ffmpeg and a Linux x86_64 computer. The app screenshots are in README.md here.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Linked statically, to run in the older system of the container.
(cd "$root/apps/agent" &&
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p pocketop-tui --example demo \
    --target x86_64-unknown-linux-gnu)
cp "$root/apps/agent/target/x86_64-unknown-linux-gnu/release/examples/demo" "$work/demo"
cp "$root/scripts/readme-demo/demo.tape" "$work/"

# DEMO_AT: an evening on which a build starts while the recording runs.
docker run --rm --memory=2g --network=none --user "$(id -u):$(id -g)" -e HOME=/tmp \
  -e DEMO_AT=1798314390 -v "$work:/vhs" -v "$work/demo:/demo:ro" \
  ghcr.io/charmbracelet/vhs demo.tape

# Far smaller: one palette, and only what changes in each picture.
ffmpeg -y -loglevel error -i "$work/demo.gif" -vf \
  "split[a][b];[a]palettegen=max_colors=64:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
  "$root/docs/images/demo.gif"
ls -l "$root/docs/images/demo.gif"
