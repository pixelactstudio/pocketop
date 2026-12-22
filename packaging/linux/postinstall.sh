#!/bin/sh
# After installing and upgrading, for .deb and .rpm. Does the same as `sudo pocketop install`:
# that command sees that the program is in /usr/bin, and leaves it there.

case "$1" in
abort-*) exit 0 ;;
esac
# Such as in a container: there is nothing that could start the agent.
[ -d /run/systemd/system ] || exit 0
# Who switched the agent off wants it to stay off after an upgrade.
if [ -e /etc/systemd/system/pocketop.service ] &&
	! systemctl is-enabled --quiet pocketop.service; then
	exit 0
fi
# A failure here must not leave the package half installed.
/usr/bin/pocketop install || echo "The agent does not run yet. Try: sudo pocketop install"
exit 0
