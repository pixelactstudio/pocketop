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
| `pocketop install --owner <user>` | Lets this user use the agent, by name or number, instead of the one who runs it. Linux and macOS |
| `pocketop install --helper` | Also installs the [helper](security.md#the-helper), which lets paired devices end processes and restart services |
| `pocketop setup` | Asks the questions of the [first start](install.md#the-first-start) again: Docker, look, alerts, your other computers and phone |
| `pocketop setup --docker` | Only gives the agent [access to Docker](install.md#linux), without a question. Needs an administrator |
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
| `pocketop api` | All [data and actions](api.md) for your own programs, as JSON on stdin and stdout. With `--help`, the requests and examples |

## In the browser

[In the browser](web.md) explains the page.

| Command | Does |
|---|---|
| `pocketop web` | Shows this computer and your other machines on a page in the browser, live, and runs until Ctrl-C. Only this computer can reach the page. On Linux, it opens `http://127.0.0.1:7678`, where your own browser [needs no link](web.md#who-needs-a-link). On macOS and Windows, it opens a link that signs in once. Whoever is signed in can do [everything the page can](web.md#what-the-page-may-do) |
| `pocketop web --link` | Also gives a link that signs one browser in, once, within five minutes, for a browser that Pocketop [cannot recognise as yours](web.md#who-needs-a-link). With `--tailscale on`, the link is for the Tailscale address, and also comes as a QR code |
| `pocketop web --port <port>` | Uses another port than 7678. Without it, `port` in [your config file](configuration.md#web). `pocketop web` alone first takes the port of the page that [starts with your login](web.md#keep-it-on), if that one runs. After you change the file, run `--always on` or `--tailscale on` again |
| `pocketop web --no-open` | Only prints the address or the link, as `open = false` in [your config file](configuration.md#web) does |
| `pocketop web --always on` | Starts the page [with your login](web.md#keep-it-on), and now. `off` stops it and removes that, also from Tailscale |
| `pocketop web --tailscale on` | The same as `--always on`, and Tailscale [passes the page on](web.md#from-a-phone-or-another-computer) to your other devices. Prints a short address to type there, such as `atlas:7678`. Devices that are signed in to Tailscale as you [need no link](web.md#who-needs-a-link). For other devices, add `--link`. A computer with a tag gets that link without it. Tailscale takes the port of the page and the one after it, or [`tailscale_port`](configuration.md#web) of your config file. `off` stops passing it on, and the page stays on for this computer |

The page finds machines in your Tailscale and your SSH config, or takes the link of `pocketop pair`. See
[Add a machine](web.md#add-a-machine), and [From a phone or another computer](web.md#from-a-phone-or-another-computer)
to reach the page from elsewhere.

## What is going on

| Command | Does |
|---|---|
| `pocketop why` | Says what is out of the ordinary in the last 10 minutes, and which programs cause it |
| `pocketop why --at <time>` | Says [what happened around a moment](#what-happened-back-then) in the past |

```console
$ pocketop why
The processor was 75% busy. Usually it stays below 19%.
    rustc: 300% of one core, on average 2% of one core
eth0 received 8.6 MB/s. Usually it stays below 0.4 MB/s.
    curl: 8.5 MB/s, on average 3 KB/s
```

Usual is what this machine did in the seven days before, for 95% of the time. So a busy server is not
told that it is busy, and a quiet one is told early. The programs are those that use the most more than
their own average of these days, at most three. Alerts that are firing come first, then the warnings
of the last hour, such as a service that failed or a machine that
[went down](history.md#after-a-restart). It needs the agent and at least an hour of its history.

### What happened back then

`--at` looks at the five minutes before a moment and the five after it. The time can be `15:37` (the last
time it was 15:37), `15:37:12`, or with a date: `"2026-12-29 15:37"`. It is the time of the machine.

```console
$ pocketop why --at 15:37
Around 15:37, from 15:32:00 to 15:42:00. Each line is a fact of its own, not a cause of the next.

15:37:08  last seen backup-sync (backup.service)
15:37:10  started   in new container web: init, devd and 14 more
15:37:12  crash     xserver of display.service crashed: it stopped itself after it found a mistake (SIGABRT). It was process 4242
15:37:12  started   xserver (display.service); the one before was last seen 15:37:08
15:37:13  error     greeter: could not read the number of the display
Not listed: 512 starts and 600 ends of processes, most often 266 rustc, 23 node.

Load from 15:32:00 to 15:42:00, compared with the week before:
The processor was 75% busy. Usually it stays below 19%.
    rustc: 300% of one core, on average 2% of one core
```

It tells, in the order of time:

- What happened: [crashes and programs killed for memory](how-it-works.md#how-programs-end), services that
  failed or were restarted, [restarts of the machine](history.md#after-a-restart), alerts, and containers
  if the agent [follows them](configuration.md#sampling).
- What started and ended, of programs that rarely run: fewer than 20 processes in the week before. What
  started together in one container or service is one line. The rest is only counted, and threads of the
  kernel are left out. `last seen` means that the process ended later, before the next look at the processes
  (about 30 seconds). Of the processes that started between two looks, only the 10 that used the most are
  recorded, so a short command can be missing, such as during a build.
- Errors in the log, each kind once with a count. You see those that you may read yourself.
- Times with nothing recorded, such as when the machine was off.
- What was out of the ordinary with the load, compared with the week before that time.

Facts stand next to each other in time. Pocketop does not say that one caused another. Single processes are
kept for [14 days](configuration.md#history), and then there are only sums by app. It says so when it cannot
tell something, such as for such an old time, or when you may only read your own lines of the log.

## Metrics

| Command | Does |
|---|---|
| `pocketop metrics` | Prints the current readings once, in the text format of Prometheus, and ends. It opens no port. [Examples](examples.md#prometheus) shows how to collect them |

## For AI agents

Paste this into the `AGENTS.md` or `CLAUDE.md` of a machine that runs Pocketop, so that an AI agent asks it
before it guesses:

```markdown
## What happened on this machine
Pocketop records load, processes, services, alerts and restarts, and on Linux crashes and programs
killed for memory. Ask it before you guess why something was slow, broke or restarted:
- `pocketop why`: alerts, warnings of the last hour, and what is unusual now.
- `pocketop why --at 15:37` (or `--at "2026-12-29 15:37"`): what happened around that moment: crashes,
  starts and ends, errors in the log, load. Facts close in time, not causes. Start here when something broke.
- `echo '{"id":1,"request":{"type":"events","range":{"from":0,"to":9999999999999},"kinds":[],"limit":50}}' | pocketop api`
  lists the newest events. Times are Unix milliseconds.
- `pocketop api --help`: history, the processes of a past moment, usage and logs.
```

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

[Android app](android.md) shows it step by step. A [page in the browser](web.md#add-a-machine) on another
computer pairs the same way, and is a device too. A device can be named by its name or its ID.

| Command | Does |
|---|---|
| `pocketop pair` | Asks how the device connects and what it may do. Then it shows a QR code that works once, for five minutes |
| `pocketop pair --tailscale`, `--lan`, `--network <interface>` | Does not ask for the network. Several can be given. `--network` names another private one, such as `wg0` |
| `pocketop pair --allow-kill`, `--allow-services` | The device may end processes or restart services. Needs an administrator |
| `pocketop pair --allow-alerts`, `--allow-logs`, `--allow-settings` | The device may change alerts and quiet hours, read the log, or change what is recorded. Needs an administrator |
| `pocketop pair --allow-invite` | The device may [let other devices in](security.md#letting-other-devices-in) and remove them. Needs an administrator |
| `pocketop pair --enable` | Also turns access on in the [config](configuration.md#remote), if it is off there. Needs an administrator |
| `pocketop devices` | Shows the devices in a menu: pick one to change what it may do, or to remove it. In a script, the same as `list` |
| `pocketop devices list` | Lists the devices, with what they may do and when they were last connected, also those that are in without pairing. `--json` for programs |
| `pocketop devices allow` | Asks which device, and shows its rights to switch them on and off. Needs an administrator, unless it may only look afterwards |
| `pocketop devices allow <device> --kill` | Gives a right: `--kill`, `--services`, `--alerts`, `--logs`, `--settings` or `--invite`, also several. With `--only`, it loses all others |
| `pocketop devices deny <device> --kill` | Takes a right away |
| `pocketop devices revoke <device>` | Forgets a device. It cannot connect any more. Asks which one if you name none |
| `pocketop devices trust` | Lets the devices of your Tailscale account look at this machine [without pairing](configuration.md#people). Needs an administrator |

In a terminal on Linux and macOS, these commands start `sudo` by themselves when they need an administrator. In a
script they ask nothing.

## Completions

`pocketop completions <shell>` prints them for `bash`, `zsh`, `fish`, `powershell` and `elvish`.
The packages install them.

## Environment

| Variable | Meaning |
|---|---|
| `POCKETOP_CONFIG` | Another config file. The interface then ignores your own one |
| `POCKETOP_STATE` | Another directory for the history, the certificate and the paired devices, for the saved views of the interface, and for the [files of the page in the browser](security.md#what-is-kept-where) |
| `POCKETOP_SOCKET` | Another socket or named pipe between the agent and the interface. Set it for both |
| `POCKETOP_INGEST` | Another address for usage data and crash reports. When it is empty, nothing is sent |
| `NO_COLOR` | Turns off all colors of the interface |
