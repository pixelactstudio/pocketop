#!/bin/sh
# Downloads nfpm, which builds the packages for Linux, into a directory.
#
#   packaging/get-nfpm.sh <directory>
set -eu

directory=${1:?directory}
version=2.49.2
case $(uname -m) in
x86_64)
	file=nfpm_${version}_Linux_x86_64.tar.gz
	sum=494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15
	;;
aarch64)
	file=nfpm_${version}_Linux_arm64.tar.gz
	sum=c8fbda66464c76d0dff238ac6edbca5d818c14b333a10611f7dd9a492b7cefde
	;;
esac
curl -fsSLo "$directory/$file" "https://github.com/goreleaser/nfpm/releases/download/v$version/$file"
echo "$sum  $directory/$file" | sha256sum --check
tar -xzf "$directory/$file" -C "$directory" nfpm
