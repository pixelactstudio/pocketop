---
title: Commands
description: Everything the command line can do
---

`pocketop` without a command opens the [terminal interface](tui.md), or the [face](faces.md)
of your choice. `pkt` is [short for `pocketop`](install.md#the-short-name) in all commands. `pocketop help <command>`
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

## In the browser

| Command | Does |
|---|---|
| `pocketop web` | Shows this computer and your paired machines on a page in the browser, live. It prints a link that works once, opens it and runs until Ctrl-C. Only this computer can reach the page. A browser that signs in with the link can also read logs, and add and remove machines. When it already runs, this gives a new link |
| `pocketop web --control` | The same, and the link also lets the browser end processes, restart services, and change alert rules, receivers and what is recorded. That right ends after 12 hours, or when `pocketop web` stops |
| `pocketop web --port <port>` | Uses another port than 7678. Without it, the port of the page that [starts with your login](#always-on), if that one runs |
| `pocketop web --no-open` | Only prints the link |
| `pocketop web --always on` | Starts the page [with your login](#always-on), and now. `off` stops it and removes that |
| `pocketop web --url <address>` | Gives the link this address in place of `http://127.0.0.1:<port>`, for a proxy in front, and opens no browser. `http://` or `https://`, a host and perhaps a port |

To show another machine on the page, run `pocketop pair` there and give the link to the page. That
machine sees it as a paired device: it may only look, until an administrator there allows more. See
[what the page may do](security.md#the-page-in-the-browser).

### Always on

`pocketop web --always on` keeps the page running from your login on. It runs as you, never as root or
as part of the agent, and prints a link as `pocketop web` does. Run it again with `--port` to change the
port.

| | What it makes | Where it says `Signed in: …` and errors |
|---|---|---|
| Linux | The systemd user unit `pocketop-web.service`. Without systemd, it changes nothing | `journalctl --user -u pocketop-web` |
| macOS | The LaunchAgent `dev.pocketop.web` | `~/Library/Logs/pocketop-web.log` |
| Windows | An entry `Pocketop web` in the programs that start with your login. No window, no administrator | Nowhere |

On Linux, it runs while you are logged in. On a server, `loginctl enable-linger` keeps it running without
a login.

For a new link, run `pocketop web` or `pocketop web --control`. They find it on its port.
After an update, the page goes on with the new program within a minute. Browsers stay signed in, but need
a new link to [read logs, add machines or change things](security.md#the-page-in-the-browser) again.

### From another device

The page listens on this computer only. [Tailscale](https://tailscale.com) can pass it on to your other
devices:

```sh
pocketop web --always on                          # or keep `pocketop web` running
tailscale serve --bg 7678
pocketop web --url https://atlas.example.ts.net   # a link for the other device
```

Use the address that `tailscale serve` prints, and `tailscale serve status` shows again. On Linux,
`tailscale serve` needs `sudo`, unless you are the operator of Tailscale. `tailscale serve --https=443 off`
ends it.

The traffic stays in your tailnet. Everybody in the tailnet can load the page, but only a link signs in, so
give it to nobody. Do not use `tailscale funnel` for this: it puts the page into the internet.

## What is going on

| Command | Does |
|---|---|
| `pocketop why` | Says what is out of the ordinary in the last 10 minutes, and which programs cause it |

```console
$ pocketop why
The processor was 75% busy. Usually it stays below 19%.
    rustc: 300% of one core, on average 2% of one core
eth0 received 8.6 MB/s. Usually it stays below 0.4 MB/s.
    curl: 8.5 MB/s, on average 3 KB/s
```

Usual is what this machine did in the seven days before, for 95% of the time. So a busy server is not
told that it is busy, and a quiet one is told early. The programs are those that use the most more than
their own average of these days, at most three. Alerts that are firing, and services that failed in
the last hour, come first. It needs the agent and at least an hour of its history.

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

[Android app](android.md) shows it step by step. A device can be named by its name or its ID.

| Command | Does |
|---|---|
| `pocketop pair` | Asks how the device connects and what it may do. Then it shows a QR code that works once, for five minutes |
| `pocketop pair --tailscale`, `--lan` | Does not ask for the network |
| `pocketop pair --allow-kill`, `--allow-services` | The device may end processes or restart services. Needs an administrator |
| `pocketop pair --allow-alerts`, `--allow-logs`, `--allow-settings` | The device may change alerts and quiet hours, read the log, or change what is recorded. Needs an administrator |
| `pocketop pair --enable` | Also turns access on in the [config](configuration.md#remote), if it is off there. Needs an administrator |
| `pocketop devices` | Shows the devices in a menu: pick one to change what it may do, or to remove it. In a script, the same as `list` |
| `pocketop devices list` | Lists the devices, with what they may do and when they were last connected. `--json` for programs |
| `pocketop devices allow` | Asks which device, and shows its rights to switch them on and off. Needs an administrator, unless it may only look afterwards |
| `pocketop devices allow <device> --kill` | Gives a right: `--kill`, `--services`, `--alerts`, `--logs` or `--settings`, also several. With `--only`, it loses all others |
| `pocketop devices deny <device> --kill` | Takes a right away |
| `pocketop devices revoke <device>` | Forgets a device. It cannot connect any more. Asks which one if you name none |

In a terminal on Linux and macOS, these commands start `sudo` by themselves when they need an administrator. In a
script they ask nothing.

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
