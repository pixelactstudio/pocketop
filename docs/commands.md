---
title: Commands
description: Everything the command line can do
---

`pocketop` without a command opens the [terminal interface](tui.md), or the [face](faces.md)
of your choice. `pocketop help <command>`
explains a command, and `pocketop --version` prints the version.

## The agent

| Command | Does |
|---|---|
| `pocketop install` | Installs the agent as a service, or upgrades it. Needs an administrator |
| `pocketop install --helper` | Also installs the [helper](security.md#the-helper), which lets paired devices end processes and restart services |
| `pocketop update` | Gets the newest release and [installs it](install.md#upgrade). `--check` only says whether there is one |
| `pocketop update --automatic on` | Lets the system do that every night, without asking. `off` stops it. Needs an administrator |
| `pocketop uninstall` | Removes the agent. Config and history stay |
| `pocketop uninstall --purge` | Also deletes config, history and paired devices, after asking |
| `pocketop start` | Starts the agent. Needs an administrator |
| `pocketop stop` | Stops it until the machine starts the next time. Needs an administrator |
| `pocketop status` | Whether it runs, what it uses and what is missing. `--json` for programs |
| `pocketop report` | Writes a file for a [bug report](troubleshooting.md#still-wrong). Nothing is sent |
| `pocketop agent` | Runs the agent in the foreground, for [systems without systemd](install.md#linux) |

## Faces

| Command | Does |
|---|---|
| `pocketop --face <name>` | Opens this [face](faces.md) instead of the one in the config. `default` is the built-in one |
| `pocketop face list` | Lists the faces. The one in use has a star |
| `pocketop face install <name>...` | Gets [ready-made ones](faces.md#ready-made-ones) from the release, or their newest version |
| `pocketop face use <name>` | Opens this one from now on. `default` is the built-in one |
| `pocketop face remove <name>` | Deletes one |
| `pocketop face new <name>` | Makes your own: a small one that works, to start from |
| `pocketop api` | All [data and actions](api.md) for your own programs, as JSON on stdin and stdout |

## What is going on

| Command | Does |
|---|---|
| `pocketop why` | Says what is out of the ordinary in the last 10 minutes, and which programs cause it |

```console
$ pocketop why
The processor was 75% busy. Usually it stays below 19%.
    rustc: 300% of one core, on average 2% of one core
eth0 received 8.6 MB/s. Usually it stays below 0.4 MB/s.
    curl: 8.5 MB/s, on average 0.0 MB/s
```

Usual is what this machine did in the seven days before, for 95% of the time. So a busy server is not
told that it is busy, and a quiet one is told early. The programs are those that use the most more than
their own average of these days, at most three. Alerts that are firing, and services and containers
that failed in the last hour, come first. It needs the agent and at least an hour of its history.

## Metrics

| Command | Does |
|---|---|
| `pocketop metrics` | Prints the current readings once, in the text format of Prometheus, and ends. It opens no port. [Examples](examples.md#prometheus) shows how to collect them |

## Config and alerts

| Command | Does |
|---|---|
| `pocketop config path` | Prints where the config file is |
| `pocketop config check` | Looks for mistakes in it. Needs an administrator, because the file can hold passwords |
| `pocketop alerts list` | The rules in use, and which ones are firing. `--json` for programs |
| `pocketop alerts test <receiver>` | Sends a test message to a [receiver](alerts.md#receivers) |

## Usage data and crash reports

[Usage data](telemetry.md) explains them.

| Command | Does |
|---|---|
| `pocketop telemetry` | Whether they are on, and what is collected |
| `pocketop telemetry show` | Prints exactly what gets sent, as JSON |
| `pocketop telemetry off` | Turns both off. `off usage` and `off crashes` turn off only one |
| `pocketop telemetry on` | Turns both on, or one of them in the same way |

## Paired devices

These need [`[remote]`](configuration.md#remote) to be on. [Android
app](android.md) shows it step by step.

| Command | Does |
|---|---|
| `pocketop pair` | Shows a QR code that works once, for five minutes |
| `pocketop pair --tailscale`, `--lan` | Only shows a code if the agent listens on that network. The config chooses it |
| `pocketop pair --allow-kill`, `--allow-services` | The device may end processes or restart services. Needs an administrator |
| `pocketop pair --allow-alerts`, `--allow-logs`, `--allow-settings` | The device may change alerts and quiet hours, read the log, or change what is recorded. Needs an administrator |
| `pocketop devices list` | Lists the devices with their IDs. `--json` for programs |
| `pocketop devices allow <id>` | Sets everything a device may do: `--kill`, `--services`, `--alerts`, `--logs`, `--settings`, or nothing to let it only look. Giving a right needs an administrator |
| `pocketop devices revoke <id>` | Forgets a device. It cannot connect any more |

## Completions

`pocketop completions <shell>` prints them for `bash`, `zsh`, `fish`, `powershell` and `elvish`.
The packages install them.

## Environment

| Variable | Meaning |
|---|---|
| `POCKETOP_CONFIG` | Another config file. The interface then ignores your own one |
| `POCKETOP_STATE` | Another directory for the history, the certificate and the paired devices, and for the saved views of the interface |
| `POCKETOP_SOCKET` | Another socket or named pipe between the agent and the interface. Set it for both |
| `POCKETOP_INGEST` | Another address for usage data and crash reports. When it is empty, nothing is sent |
| `NO_COLOR` | Turns off all colors of the interface |
