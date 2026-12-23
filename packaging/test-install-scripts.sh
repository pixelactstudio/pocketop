#!/bin/bash
# Installs a program with the scripts of the website, and removes it again. Only for machines that
# nobody needs, such as those of CI.
#
#   packaging/test-install-scripts.sh <program>
set -euo pipefail

program=${1:?path of the program}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
server=
# shellcheck disable=SC2329 # Called by the trap.
finish() {
	# Windows deletes no directory that something still works in.
	cd /
	if [ -n "$server" ]; then
		kill "$server"
		wait "$server" || true
	fi
	rm -rf "$work"
}
trap finish EXIT

windows=
[ "${RUNNER_OS:-}" != Windows ] || windows=1
target=$(uname -m)-unknown-linux-gnu
[ -z "$windows" ] || target=x86_64-pc-windows-msvc
name=pocketop-$target
mkdir "$work/$name"
cp "$program" "$work/$name"
cd "$work"
if [ -n "$windows" ]; then
	7z a "$name.zip" "$name" >/dev/null
	sha256sum -- *.zip >SHA256SUMS
else
	tar -czf "$name.tar.gz" "$name"
	sha256sum -- *.tar.gz >SHA256SUMS
fi
"$(command -v python3 || command -v python)" -m http.server 8765 --bind 127.0.0.1 2>/dev/null &
server=$!
export POCKETOP_DOWNLOADS=http://127.0.0.1:8765
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 -o /dev/null $POCKETOP_DOWNLOADS/SHA256SUMS

run() {
	if [ -z "$windows" ]; then
		sh -s -- "$@" <"$root/apps/web/public/install.sh"
		return
	fi
	# Windows PowerShell, which is what people have. The way the website says it.
	local script
	script=$(cygpath -w "$root/apps/web/public/install.ps1")
	powershell -NoProfile -ExecutionPolicy Bypass -Command \
		"& ([scriptblock]::Create((Get-Content -Raw '$script'))) $*"
}

if [ -n "$windows" ]; then
	run -Cli
	"$LOCALAPPDATA/Programs/pocketop/pocketop.exe" --version
	run
	"$PROGRAMFILES/pocketop/pocketop.exe" status
	"$PROGRAMFILES/pocketop/pocketop.exe" uninstall
else
	run --cli
	~/.local/bin/pocketop --version
	run
	/usr/local/bin/pocketop status
	sudo /usr/local/bin/pocketop uninstall
fi

# A file that is not what the release says it is.
sed 's/^...../00000/' SHA256SUMS >changed && mv changed SHA256SUMS
if run "$([ -n "$windows" ] && echo -Cli || echo --cli)"; then
	echo "It installed a file with a wrong checksum" >&2
	exit 1
fi
echo "The install scripts work."
