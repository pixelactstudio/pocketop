if systemctl is-enabled --quiet pocketop.service 2>/dev/null; then
	/usr/bin/pocketop install || echo 'The agent does not run yet. Try: sudo /usr/bin/pocketop install'
fi
