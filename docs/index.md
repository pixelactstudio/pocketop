---
title: Introduction
description: What Pocketop is, and the first steps
---

Pocketop is a system monitor for Linux and Windows. One program does two jobs:

- `pocketop` opens an interface in the terminal: CPU, memory, disks, network, GPU, temperatures,
  battery, processes, services, containers, open ports and logs.
- The **agent** is a small background service. It records what the machine does, so you can look
  back later, and sends alerts.

The interface also works without the agent, only without history, alerts and network use per
process. [`pocketop web`](web.md) shows this computer and your other machines on a page in the browser, and
an [Android app](android.md) can pair with the agent. macOS builds, but gets best-effort support only.

```mermaid
flowchart LR
  machine[Your machine] -->|is read by| agent[Agent<br/>always on]
  agent -->|keeps| history[(History)]
  agent -->|sends| alerts[Alerts to your phone,<br/>chat or mailbox]
  agent <--> tui[Terminal<br/>pocketop]
  agent <--> web[Browser<br/>pocketop web]
  agent <--> app[Android app]
  agent <--> ai[AI agents<br/>and scripts]
```

There are no accounts and there is no cloud. What Pocketop records stays on your machine. To make it better,
it sends [usage data and crash reports](telemetry.md), which are not linked to your name and easy to turn off.
It also asks GitHub once a day whether there is [a newer version](install.md#upgrade), which you can turn off too.

![Overview: processor, memory, network, disks, graphics card and temperatures](images/overview.png)

## First steps

1. [Install](install.md) the program and the agent.
2. Run `pocketop`. The number keys switch tabs, and `?` lists the keys of the current one.
3. Run `pocketop status`. It says what the agent does, what it uses, and what it cannot measure.
4. Add a [receiver](alerts.md#receivers), so that alerts reach your phone: press `7`, then `m`.
   The rules for common problems are there from the start.
5. If you work with Claude Code, Codex or another AI agent, [tell it about Pocketop](ai-agents.md) with one
   line. Then it can look up why something was slow or broke, instead of guessing.

## What do you want to do?

| I want to | Do this |
|---|---|
| See what this computer does now | `pocketop` |
| Know why it is slow | `pocketop why` |
| Know what happened at 15:37 | [`pocketop why --at 15:37`](commands.md#what-happened-back-then) |
| Find out what used the network this month | `pocketop`, then `6`: [History](tui.md#history) |
| See it in the browser | [`pocketop web`](web.md) |
| See my server in the browser of my computer | [Add a machine](web.md#add-a-machine) |
| See my computer on my phone | [`pocketop pair`](android.md#pair), and the Android app |
| Get a message when something is wrong | [Add a receiver](alerts.md#receivers) |
| Be told when one program stops | [Write a rule](alerts.md#rules) |
| Keep less, or for longer | [`[history]`](configuration.md#history) |
| Put the numbers into Prometheus or a script | [`pocketop metrics`](examples.md#prometheus), [`pocketop api`](api.md) |
| Get rid of it | [Uninstall](install.md#uninstall) |

## The words

| Word | Means |
|---|---|
| **Agent** | The service in the background that records and sends alerts. It has nothing to do with AI. Where these docs mean an AI agent, they say so |
| **Interface** | What `pocketop` opens in the terminal |
| **Face** | Another interface in its place, [ready-made or your own](faces.md) |
| **Page** | What `pocketop web` shows in the browser |
| **Machine** | A computer or server with Pocketop on it |
| **Device** | A phone, or the page of another computer, that [may connect](install.md#paired-devices) to a machine |
| **Pair** | To let a device in, with a code that works once |
| **Right** | What a device may do besides looking, such as [ending processes](permissions.md#rights-of-a-device) |
| **Helper** | A second small service that ends processes and restarts services [for devices](security.md#the-helper) |
| **Rule** | [What to watch for](alerts.md#rules), such as a disk that is almost full. A **preset** is a rule that comes with Pocketop |
| **Receiver** | [Where the message goes](alerts.md#receivers): ntfy, email, Telegram and others |
| **History** | [What was recorded](history.md), in a database on the machine |

## Where to read on

**Use it**

- [Terminal interface](tui.md): tabs, keys and themes
- [Linux, Windows and macOS](platforms.md): what is different on each
- [Faces](faces.md): ten other interfaces, and how to choose one
- [In the browser](web.md): the page of `pocketop web`
- [Android app](android.md): how to install and pair it
- [Alerts](alerts.md): rules, receivers and quiet hours
- [AI coding agents](ai-agents.md): a text for the memory of Claude Code, Codex and others
- [Commands](commands.md): everything the command line can do
- [Configuration](configuration.md): every setting, with its default and its limits
- [Permissions](permissions.md): what each part may do, and what takes an administrator
- [Network and ports](network.md): who connects to whom, and what to open in a firewall
- [When something is wrong](troubleshooting.md): messages, strange numbers, and what to do

**Make your own**

- [Build a face](build-a-face.md): your own interface in any language, or let an AI make it
- [Data and requests](api.md): everything your own programs can ask for, with examples
- [Examples](examples.md): small scripts to copy

**Understand it**

- [The service](service.md): what runs in the background, what it costs, and how you control it
- [How it works](how-it-works.md): the parts of the program and what happens between them
- [Calculations](calculations.md): what each number means and how it is worked out
- [History](history.md): what is kept, where, and for how long
- [Security](security.md): who may do what, and what leaves the machine
- [Usage data and crash reports](telemetry.md): what is sent to the makers, and how to turn it off
- [Device protocol](protocol.md): how the Android app and the page connect to a machine

## What each system reports

Linux tells the most, Windows nearly as much, and macOS less. [Linux, Windows and
macOS](platforms.md#what-each-can-measure) has the whole list. `pocketop status` says what is missing on yours,
and why.
