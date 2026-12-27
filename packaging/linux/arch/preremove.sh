if [ -e /etc/systemd/system/pocketop.service ]; then
	/usr/bin/pocketop uninstall || echo 'The agent could not be removed completely.'
fi
