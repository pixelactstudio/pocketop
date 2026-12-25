#!/usr/bin/env bash
# Packs all ready-made frontends into one archive that only has to be unpacked in the folder
# `frontends`. Build them first.
#
#   packaging/frontends.sh <directory with the programs> <archive.tar.gz or archive.zip>
set -euo pipefail

programs=$(cd "$1" && pwd)
mkdir -p "$(dirname "$2")"
archive=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for manifest in "$root"/apps/frontends/*/frontend.toml; do
	name=$(basename "$(dirname "$manifest")")
	program=$programs/$name
	if [ -f "$program.exe" ]; then program=$program.exe; fi
	mkdir "$work/$name"
	cp "$manifest" "$(dirname "$manifest")/README.md" "$root/LICENSE" "$program" "$work/$name"
done
rm -f "$archive"
cd "$work"
case $archive in
	*.zip) 7z a "$archive" . >/dev/null ;;
	*)
		# Root refuses programs that belong to somebody else, so the user of the build must not be in it.
		if tar --version | grep -q GNU; then
			tar -czf "$archive" --owner=0 --group=0 -- *
		else
			tar -czf "$archive" --uid 0 --gid 0 -- *
		fi
		;;
esac
