#!/bin/sh
# Lets Git push with the deploy key in KEY. Only for the machines of GitHub, because it changes the
# settings of Git and SSH.
set -eu

install -m 700 -d ~/.ssh
(umask 077 && printf '%s\n' "$KEY" >~/.ssh/deploy)
gh api meta --jq '.ssh_keys[] | "github.com " + .' >~/.ssh/known_hosts
git config --global core.sshCommand "ssh -i ~/.ssh/deploy -o IdentitiesOnly=yes"
git config --global user.name pocketop
git config --global user.email pocketop@users.noreply.github.com
