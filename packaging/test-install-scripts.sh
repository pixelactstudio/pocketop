#!/bin/bash
# Installs a program with the scripts of the website, updates it, and removes it again. Only for
# machines that nobody needs, such as those of CI.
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
"$(command -v python3 || command -v python)" - 2>server.log <<'EOF' &
from http.server import SimpleHTTPRequestHandler
from socketserver import TCPServer


class Release(SimpleHTTPRequestHandler):
    # As GitHub leads to the newest release. `pocketop update` asks for nothing else this way.
    def do_HEAD(self):
        self.send_response(302)
        self.send_header("Location", "/releases/tag/v999.0.0")
        self.end_headers()


# Not HTTPServer: it looks up the name of the machine first, which can take long on Windows.
TCPServer(("127.0.0.1", 8765), Release).serve_forever()
EOF
server=$!
export POCKETOP_DOWNLOADS=http://127.0.0.1:8765
curl -fsS --retry 30 --retry-connrefused --retry-delay 1 -o /dev/null $POCKETOP_DOWNLOADS/SHA256SUMS || {
	cat server.log >&2
	exit 1
}

run() {
	if [ -z "$windows" ]; then
		sh -s -- "$@" <"$root/apps/web/public/install.sh"
		return
	fi
	# Windows PowerShell, which is what people have. The way the website says it.
	local script
	script=$(cygpath -w "$root/apps/web/public/install.ps1")
	powershell -NoProfile -ExecutionPolicy Bypass -Command \
		"& ([scriptblock]::Create((Get-Content -Raw '$script'))) -From $POCKETOP_DOWNLOADS $*"
}

if [ -n "$windows" ]; then
	run -Cli
	"$LOCALAPPDATA/Programs/pocketop/pocketop.exe" update
	"$LOCALAPPDATA/Programs/pocketop/pocketop.exe" --version
	run
	installed=$PROGRAMFILES/pocketop/pocketop.exe
	"$installed" update
	"$installed" status
	"$installed" update --automatic on
	# This one asks GitHub, which has nothing newer.
	schtasks //Run //TN "Pocketop update"
	for _ in $(seq 30); do
		# While it runs, and before that, this is something else than 0.
		result=$(powershell -NoProfile -Command \
			"(Get-ScheduledTaskInfo 'Pocketop update').LastTaskResult" | tr -d '\r')
		[ "$result" != 0 ] || break
		sleep 1
	done
	[ "$result" = 0 ]
	"$installed" uninstall
	if schtasks //Query //TN "Pocketop update" 2>/dev/null; then
		echo "The scheduled task is still there" >&2
		exit 1
	fi
else
	run --cli
	~/.local/bin/pocketop update
	~/.local/bin/pocketop --version
	~/.local/bin/pkt --version
	run
	before=$(stat -c %i /usr/local/bin/pocketop)
	/usr/local/bin/pocketop update
	[ "$(stat -c %i /usr/local/bin/pocketop)" != "$before" ]
	/usr/local/bin/pocketop status
	sudo /usr/local/bin/pocketop update --automatic on
	systemctl is-active pocketop-update.timer
	# This one asks GitHub, which has nothing newer.
	sudo systemctl start pocketop-update.service
	sudo /usr/local/bin/pocketop uninstall
	[ ! -e /etc/systemd/system/pocketop-update.timer ]
fi

# A file that is not what the release says it is.
sed 's/^...../00000/' SHA256SUMS >changed && mv changed SHA256SUMS
if run "$([ -n "$windows" ] && echo -Cli || echo --cli)"; then
	echo "It installed a file with a wrong checksum" >&2
	exit 1
fi
echo "The install scripts work."
