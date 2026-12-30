---
title: The service
description: What runs in the background, what it does all day, and how you control it
---

Pocketop has two halves. The half that you see is an interface, and you can
[replace it](faces.md). The half that you do not see is a service called the **agent**. This page is
about that one.

## What it is

The agent is the program `pocketop` itself, started as `pocketop agent` by the system when the machine
starts. On Linux it is the systemd service `pocketop.service`, on Windows the service `pocketop`. It needs no
other service, no database server and no container, and it works without the internet.

All day, it does eight things:

| It | How often |
|---|---|
| Reads processor, memory, disks, network and sensors | Every 10 seconds |
| Reads processes, services and ports | Every 30 seconds |
| Asks for the [health of the disks](calculations.md#disk-health) | Every 10 minutes |
| Compares all of it with your [alert rules](alerts.md) | With each reading |
| Writes the [history](history.md) to its database | Once a minute |
| Asks GitHub whether there is a [newer version](configuration.md#updates) | Once a day, unless you turn it off |
| Sends [usage data and crash reports](telemetry.md) | Once a day, as long as they are on |
| Answers whoever connects: interface, face, page in the browser, scripts, paired devices | At once, and every second while somebody watches |

It only looks, and changes no file of yours. Processes and services are out of its reach too, unless you
install the [helper](security.md#the-helper) and let a paired device end or restart them. Windows does not let
the service look at a few of its services, so those are missing from what it shows and records.

Without the agent, `pocketop` still shows everything live. What is missing is the past, alerts, network use
per process, and the phone.

## What it costs

At most 0.5% of one core and 20 MB of memory while nobody watches. Every change to the code is measured
against these limits. The history has a limit of its own, 500 MB unless you change it.

The limit counts the memory that only Pocketop uses. `pocketop status` can show a little more, because it
also counts program code that the system can load again at any time.

```sh
pocketop status
```

shows what yours uses now, and what it cannot measure and why.

## Control it

| | Linux | Windows, as administrator |
|---|---|---|
| Install or upgrade | `sudo pocketop install` | `pocketop install` |
| Is it running? | `pocketop status` | `pocketop status` |
| Stop it until the next start of the machine | `sudo pocketop stop` | `pocketop stop` |
| Start it | `sudo pocketop start` | `pocketop start` |
| What it says | `journalctl -u pocketop` | `C:\ProgramData\pocketop\state\agent.log` |
| Remove it, keep history | `sudo pocketop uninstall` | `pocketop uninstall` |

You never have to restart it after a change of the [config](configuration.md). It notices by itself within
seconds.

## Where its things are

| | Linux | Windows |
|---|---|---|
| Program | `/usr/local/bin/pocketop`, `/usr/bin` with a package | `C:\Program Files\pocketop` |
| Config | `/etc/pocketop/config.toml` | `C:\ProgramData\pocketop\config.toml` |
| History, paired devices | `/var/lib/pocketop` | `C:\ProgramData\pocketop\state` |
| Where programs connect | `/run/pocketop/pocketop.sock` | `\\.\pipe\pocketop` |

## Ways in

Everything that shows something is a client of the agent, and gets the same data:

```mermaid
flowchart TB
  agent[Agent] <-->|local socket| tui[pocketop<br/>built-in interface]
  agent <-->|local socket| api[pocketop api]
  agent <-->|local socket| commands[pocketop status,<br/>alerts, devices]
  api <-->|JSON lines| faces[Faces]
  api <-->|JSON lines| scripts[Scripts]
  api <-->|JSON lines| web[pocketop web<br/>page in the browser]
  agent <-->|TLS, only if you turn it on| app[Android app, or the page<br/>of another computer]
```

| You are | Use |
|---|---|
| A person at the machine | `pocketop` |
| A person with other taste | A [ready-made face](faces.md#ready-made-ones), or [your own](build-a-face.md) |
| A script or program | [`pocketop api`](api.md). [Examples](examples.md) has some to copy |
| A person who likes a browser | [`pocketop web`](web.md) |
| Somewhere else | The [Android app](android.md), or the page [through Tailscale](web.md#from-a-phone-or-another-computer) |

**The agent has no web server.** It opens no port until you [pair a
device](install.md#paired-devices) or [let devices in without pairing](configuration.md#people), and then only
in the networks that this takes. The page in the browser comes
from [`pocketop web`](web.md), a program of its own that runs as you, only when you start it or have it start
with your login, and listens on this computer only. Only [Tailscale can pass it
on](web.md#from-a-phone-or-another-computer), if you say so.

**Use `pocketop api`, not the socket.** The socket is between the parts of one version of Pocketop.
`pocketop api` adds what the agent leaves to you, such as logs and ending processes, works without the
agent, and finds the right socket by itself.

## Who may connect

On the machine, the user who installed it and administrators. Nobody else can open the socket. Over the
network, nobody until you pair a device or name somebody in [`[people]`](configuration.md#people), and then
their devices may only look, until an administrator allows more. [Security](security.md) has the whole
picture.

## Where to read on

- [How it works](how-it-works.md): the parts inside, and the way of a number from the kernel to the disk
- [Calculations](calculations.md): what each number means
- [History](history.md): what is kept, and for how long
- [Install](install.md): every system, and what the agent may do on it
