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
process. An [Android app](android.md) can pair with the agent. macOS builds, but gets best-effort support only.

There are no accounts, there is no cloud, and nothing is sent anywhere unless you set it up.

![Overview: processor, memory, network, disks, graphics card and temperatures](images/overview.png)

## First steps

1. [Install](install.md) the program and the agent.
2. Run `pocketop`. The number keys switch tabs, and `?` lists the keys of the current one.
3. Run `pocketop status`. It says what the agent does, what it uses, and what it cannot measure.
4. Add a [receiver](alerts.md#receivers), so that alerts reach your phone: press `7`, then `m`.
   The rules for common problems are there from the start.

## Where to read on

- [Terminal interface](tui.md): tabs, keys and themes
- [Frontends](frontends.md): another interface, or your own in any language
- [Android app](android.md): how to install and pair it
- [Alerts](alerts.md): rules, receivers and quiet hours
- [Commands](commands.md): everything the command line can do
- [Configuration](configuration.md): every setting, with its default and its limits
- [How it works](how-it-works.md): the parts of the program and what happens between them
- [Calculations](calculations.md): what each number means and how it is worked out
- [Data and requests](api.md): everything your own programs can ask for
- [Security](security.md): who may do what, and what leaves the machine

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
