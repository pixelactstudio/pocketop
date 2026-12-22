#!/bin/sh
# Before removing, for .deb ("remove") and .rpm (0 packages left). Not when upgrading.

case "$1" in
remove | 0) ;;
*) exit 0 ;;
esac
[ -d /run/systemd/system ] || exit 0
/usr/bin/pocketop uninstall || echo "The agent could not be removed completely."
exit 0
