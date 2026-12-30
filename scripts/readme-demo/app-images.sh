#!/bin/sh
# Makes docs/images/app/*.png from screenshots of the app: smaller, with round corners, and with few
# colors. Takes the folder that holds overview.png, history.png, running.png and alerts.png.
set -eu

from=$1
to=$(cd "$(dirname "$0")/../.." && pwd)/docs/images/app
mkdir -p "$to"
r=32
# How far a point reaches into a corner, outside the circle of radius r.
corner="hypot(max(0\,max($r-X\,X-(W-1-$r)))\,max(0\,max($r-Y\,Y-(H-1-$r))))"
for name in overview history running alerts; do
  ffmpeg -y -loglevel error -i "$from/$name.png" -vf \
    "scale=480:-1:flags=lanczos,format=rgba,geq=r='r(X\,Y)':g='g(X\,Y)':b='b(X\,Y)':a='255*clip($r+0.5-$corner\,0\,1)',split[a][b];[a]palettegen=reserve_transparent=1[p];[b][p]paletteuse=dither=none:alpha_threshold=128" \
    -frames:v 1 "$to/$name.png"
done
ls -l "$to"
