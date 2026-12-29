#!/usr/bin/env bash
# Packs the ready-made faces: `pocketop-face-<name>-<target>` for each one, which `pocketop face
# install` downloads, and `pocketop-faces-<target>` with all of them. Unpacked in the folder
# `faces`, both are ready to use. Build them first.
#
#   packaging/faces.sh <directory with the programs> <target> <output directory>
set -euo pipefail

programs=$(cd "$1" && pwd)
target=$2
mkdir -p "$3"
output=$(cd "$3" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Root refuses programs that belong to somebody else, so the user of the build must not be in it.
owner=(--uid 0 --gid 0)
case $(tar --version) in *GNU*) owner=(--owner=0 --group=0) ;; esac

# pack <name of the archive> <folder>...
pack() {
	local archive=$output/$1-$target
	shift
	rm -f "$archive".*
	case $target in
	*windows*) 7z a "$archive.zip" "$@" >/dev/null ;;
	*) tar -czf "$archive.tar.gz" "${owner[@]}" -- "$@" ;;
	esac
}

names=()
cd "$work"
for manifest in "$root"/apps/faces/*/face.toml; do
	name=$(basename "$(dirname "$manifest")")
	program=$programs/$name
	if [ -f "$program.exe" ]; then
		program=$program.exe
		# Windows comes without this library, so the program would not start.
		if grep -qi vcruntime140 "$program"; then
			echo "$name needs VCRUNTIME140.dll. See apps/faces/.cargo/config.toml" >&2
			exit 1
		fi
	fi
	mkdir "$name"
	cp "$manifest" "$(dirname "$manifest")/README.md" "$root/LICENSE" "$program" "$name"
	pack "pocketop-face-$name" "$name"
	names+=("$name")
done
pack pocketop-faces "${names[@]}"
