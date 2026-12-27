#!/bin/sh
# Puts the manifest of a published release into the repository of Homebrew or Scoop.
#
#   packaging/update-manifest.sh <version> pocketop.rb git@github.com:you/homebrew-tap.git Formula
#   packaging/update-manifest.sh <version> pocketop.json git@github.com:you/scoop-bucket.git bucket
#
# Needs gh, git and node, and the right to push there.
set -eu

version=${1:?version}
file=${2:?pocketop.rb or pocketop.json}
remote=${3:?address of the Git repository}
directory=${4:?directory in it}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# These have only one version, and an older one would replace it.
latest=$(gh release view --repo pixelactstudio/pocketop --json tagName --jq .tagName)
if [ "$latest" != "v$version" ]; then
	echo "The newest release is $latest, so v$version does not go there."
	exit 0
fi
gh release download "v$version" --repo pixelactstudio/pocketop --pattern SHA256SUMS --dir "$work"
node "$root/packaging/manifests.mjs" "$version" "$work/SHA256SUMS" "$work/manifests"
if [ ! -f "$work/manifests/$file" ]; then
	echo "::warning::$file stays at the last version, because the release lacks a build that it needs."
	exit 0
fi
git clone --depth 1 "$remote" "$work/repository"
mkdir -p "$work/repository/$directory"
cp "$work/manifests/$file" "$work/repository/$directory/$file"
cd "$work/repository"
git add "$directory/$file"
if git diff --cached --quiet; then
	echo "It is up to date."
	exit 0
fi
git commit --message "pocketop $version"
git push origin HEAD:main
