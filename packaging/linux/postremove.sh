#!/bin/sh
# After `apt purge`. The program is gone by now, so this repeats what
# `pocketop uninstall --purge` deletes. .rpm has no such step.

[ "$1" = purge ] || exit 0
rm -rf /etc/pocketop /var/lib/pocketop
if id -u pocketop >/dev/null 2>&1; then
	userdel pocketop
fi
# The step before says that they stay, because it cannot know that this one follows.
echo "The config and history of Pocketop are deleted."
