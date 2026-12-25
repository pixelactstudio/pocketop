---
title: Commands
description: Everything the command line can do
---

`pocketop` without a command opens the [terminal interface](tui.md). `pocketop help <command>`
explains a command.

## The agent

| Command | Does |
|---|---|
| `pocketop install` | Installs the agent as a service, or upgrades it. Needs an administrator |
| `pocketop install --helper` | Also installs the [helper](security.md#the-helper), which lets paired devices end processes and restart services |
| `pocketop uninstall` | Removes the agent. Config and history stay |
| `pocketop uninstall --purge` | Also deletes config, history and paired devices, after asking |
| `pocketop start` | Starts the agent |
| `pocketop stop` | Stops it until the machine starts the next time |
| `pocketop status` | Whether it runs, what it uses and what is missing. `--json` for programs |

## Config and alerts

| Command | Does |
|---|---|
| `pocketop config path` | Prints where the config file is |
| `pocketop config check` | Looks for mistakes in it. Needs an administrator, because the file can hold passwords |
| `pocketop alerts list` | The rules in use, and which ones are firing. `--json` for programs |
| `pocketop alerts test <receiver>` | Sends a test message |

## Paired devices

| Command | Does |
|---|---|
| `pocketop pair` | Shows a QR code that works once, for five minutes |
| `pocketop pair --tailscale`, `--lan` | Chooses the network for this code |
| `pocketop pair --allow-kill`, `--allow-services` | The device may end processes or restart services. Needs an administrator |
| `pocketop pair --allow-alerts`, `--allow-logs`, `--allow-settings` | The device may change alerts and quiet hours, read the log, or change what is recorded. Needs an administrator |
| `pocketop devices list` | Lists the devices with their IDs. `--json` for programs |
| `pocketop devices allow <id>` | Sets what a device may do: `--kill`, `--services`, `--alerts`, `--logs`, `--settings`, or nothing to let it only look |
| `pocketop devices revoke <id>` | Forgets a device. It cannot connect any more |

## Completions

`pocketop completions <shell>` prints them for `bash`, `zsh`, `fish`, `powershell` and `elvish`.
The packages install them.

## Environment

| Variable | Meaning |
|---|---|
| `POCKETOP_CONFIG` | Another config file |
| `POCKETOP_STATE` | Another directory for the history, the certificate and the paired devices |
| `POCKETOP_SOCKET` | Another socket or named pipe between the agent and the interface. Set it for both |
| `NO_COLOR` | Turns off all colors of the interface |
