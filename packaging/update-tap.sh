#!/bin/sh
# Puts the formula of a published release into the Homebrew tap.
#
#   packaging/update-tap.sh <version> <tap, such as git@github.com:you/homebrew-tap.git>
#
# Needs gh and git, and the right to push to the tap.
set -eu

version=${1:?version}
tap=${2:?address of the tap}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

gh release download "v$version" --repo devchaudhary24k/pocketop --pattern SHA256SUMS --dir "$work"
node "$root/packaging/manifests.mjs" "$version" "$work/SHA256SUMS" "$work/manifests"
git clone --depth 1 "$tap" "$work/tap"
mkdir -p "$work/tap/Formula"
cp "$work/manifests/pocketop.rb" "$work/tap/Formula/pocketop.rb"
cd "$work/tap"
git add Formula/pocketop.rb
if git diff --cached --quiet; then
	echo "The tap is up to date."
	exit 0
fi
git commit --message "pocketop $version"
git push
