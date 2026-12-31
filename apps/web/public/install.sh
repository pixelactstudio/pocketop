#!/bin/sh
# Installs Pocketop on Linux and macOS, or upgrades it:
#
#   curl -fsSL https://pocketop.damnlabs.com/install.sh | sh
#
# With options:
#
#   curl -fsSL https://pocketop.damnlabs.com/install.sh | sh -s -- --nightly
#
#   --nightly  the newest build of main instead of the latest release
#   --cli      only the program, for you alone, in ~/.local/bin. No agent, no sudo
#
# Source: https://github.com/pixelactstudio/pocketop
set -eu

fail() {
	printf 'pocketop: %s\n' "$1" >&2
	exit 1
}

# In a function, so that nothing runs when only a part of this file arrives.
main() {
	releases=https://github.com/pixelactstudio/pocketop/releases
	from=$releases/latest/download
	only_program=
	for option; do
		case $option in
		--nightly) from=$releases/download/nightly ;;
		--cli) only_program=1 ;;
		*) fail "there is no option $option. Options: --nightly, --cli" ;;
		esac
	done
	# For tests.
	from=${POCKETOP_DOWNLOADS:-$from}

	case $(uname -m) in
	x86_64 | amd64) processor=x86_64 ;;
	aarch64 | arm64) processor=aarch64 ;;
	*) fail "there is no build for the processor $(uname -m)" ;;
	esac
	case $(uname -s) in
	Linux) target=$processor-unknown-linux-gnu ;;
	Darwin) target=$processor-apple-darwin ;;
	*) fail "there is no build for $(uname -s). On Windows, use install.ps1" ;;
	esac

	if [ -z "$only_program" ]; then
		if [ "$(uname -s)" = Linux ]; then
			[ -d /run/systemd/system ] ||
				fail "the agent needs systemd. With --cli, you get the program without it"
			# Two copies would get in the way of each other.
			[ ! -e /usr/bin/pocketop ] ||
				fail "it is installed as a package. Get the new package from $releases"
		fi
		[ "$(id -u)" = 0 ] || command -v sudo >/dev/null ||
			fail "installing the agent needs root, and there is no sudo. Run this as root"
	fi

	directory=$(mktemp -d)
	trap 'rm -rf "$directory"' EXIT
	trap 'exit 1' HUP INT TERM
	name=pocketop-$target
	echo "Downloading $name"
	for file in SHA256SUMS "$name.tar.gz"; do
		curl -fsSL --retry 3 -o "$directory/$file" "$from/$file" ||
			fail "could not download $from/$file"
	done

	expected=$(awk -v file="$name.tar.gz" '$2 == file { print $1 }' "$directory/SHA256SUMS")
	if command -v sha256sum >/dev/null; then
		found=$(sha256sum "$directory/$name.tar.gz")
	else
		found=$(shasum -a 256 "$directory/$name.tar.gz")
	fi
	if [ -z "$expected" ] || [ "${found%% *}" != "$expected" ]; then
		fail "the checksum of the download is wrong. Nothing was installed"
	fi
	tar -xzf "$directory/$name.tar.gz" -C "$directory"
	program=$directory/$name/pocketop
	version=$("$program" --version) ||
		fail "the program does not run here. On Linux it needs glibc 2.34 or newer"

	if [ -n "$only_program" ]; then
		mkdir -p "$HOME/.local/bin"
		# Not over the old one, which may be running.
		cp "$program" "$HOME/.local/bin/pocketop.new"
		mv "$HOME/.local/bin/pocketop.new" "$HOME/.local/bin/pocketop"
		echo "Installed $version in ~/.local/bin"
		# The short name, unless another program has it.
		command -v pkt >/dev/null || ln -s pocketop "$HOME/.local/bin/pkt" 2>/dev/null || true
		case :$PATH: in
		*:"$HOME/.local/bin":*) echo "Run: pocketop" ;;
		*) echo "That is not in your PATH. Run: ~/.local/bin/pocketop" ;;
		esac
	else
		if [ "$(id -u)" = 0 ]; then
			"$program" install
		else
			echo "Installing $version. This needs root, so sudo may ask for your password."
			sudo "$program" install
		fi
		echo "Do you use Claude Code, Codex or another AI agent? One line lets it look things up here:"
		echo "https://pocketop.damnlabs.com/docs/ai-agents"
	fi
}

main "$@"
