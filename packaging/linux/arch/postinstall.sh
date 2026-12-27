# With the whole path: the one of the install script may still be in /usr/local/bin.
if systemctl is-enabled --quiet pocketop.service 2>/dev/null; then
	/usr/bin/pocketop install || echo 'The agent still runs from /usr/local/bin. Try: sudo /usr/bin/pocketop install'
else
	# Arch does not start services by itself, so this only says how.
	echo 'To start the agent, run: sudo /usr/bin/pocketop install'
fi
