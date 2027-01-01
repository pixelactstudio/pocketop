#!/bin/sh
# Lets Git push with the deploy key in KEY. Only for the machines of GitHub, because it changes the
# settings of Git and SSH.
set -eu

install -m 700 -d ~/.ssh
(umask 077 && printf '%s\n' "$KEY" >~/.ssh/deploy)
gh api meta --jq '.ssh_keys[] | "github.com " + .' >~/.ssh/known_hosts
git config --global core.sshCommand "ssh -i ~/.ssh/deploy -o IdentitiesOnly=yes"
# The bot's own address. GitHub credits <name>@users.noreply.github.com to whoever has that name.
git config --global user.name 'github-actions[bot]'
git config --global user.email '41898282+github-actions[bot]@users.noreply.github.com'
