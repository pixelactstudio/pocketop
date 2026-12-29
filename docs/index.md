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

## Where to read on

**Use it**

- [Terminal interface](tui.md): tabs, keys and themes
- [Faces](faces.md): ten other interfaces, and how to choose one
- [In the browser](web.md): the page of `pocketop web`
- [Android app](android.md): how to install and pair it
- [Alerts](alerts.md): rules, receivers and quiet hours
- [Commands](commands.md): everything the command line can do
- [Configuration](configuration.md): every setting, with its default and its limits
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

| | Linux | Windows | macOS |
|---|---|---|---|
| GPU usage and memory | NVIDIA, AMD | all vendors | yes, no total memory |
| GPU temperature and power | NVIDIA, AMD | NVIDIA | no |
| Temperatures | yes | rarely shared by the system | yes |
| Battery | yes | yes | no |
| Services | systemd | service control manager | no |
| Containers | Docker, Podman | Docker, without CPU and memory | Docker, without CPU and memory |
| Open ports | yes | yes | no |
| Logs | journal | event log | no |
| Network use per process | yes, Linux 5.11 or newer, on ARM 6.4 | yes | no |
| Programs that crash or run out of memory | yes, Linux 5.11 or newer | no | no |
