---
title: Linux, Windows and macOS
description: What is different on each system, from installing to what can be measured
---

It is the same program with the same commands everywhere. What differs is what the system tells, how a
service runs there, and who may do what. Linux and Windows are both supported and tested with every change.
macOS builds, but gets best-effort support only.

## In short

- **Linux** has everything.
- **Windows** has nearly everything. Missing are containers in the history. Fans, the power of the
  processor and the sensors inside it need [another program](install.md#sensors-on-windows).
- **macOS** shows the processor, memory, disks, network, temperatures, the graphics card, processes,
  containers, services, ports, logs, crashes and the network use of each process, with history and alerts.
  The battery is there, but we have not tried it on a real MacBook yet. Missing are fans, the power of the
  processor and the health of disks.

## What it needs

| | Linux | Windows | macOS |
|---|---|---|---|
| Version | Linux 5.8 and glibc 2.34: Debian 12, Ubuntu 22.04, Fedora, Arch and newer ones | Windows 10 or newer | No fixed limit, best effort |
| Processor | x86-64, ARM64 | x86-64, ARM64 | Apple silicon, Intel |
| For the agent | systemd, or [your own service manager](install.md#linux) | Nothing | Nothing |
| To install the agent | `sudo` | A terminal that runs as administrator | `sudo`, from your own account |

## What each can measure

| | Linux | Windows | macOS |
|---|---|---|---|
| Processor, each core, memory, swap | yes | yes | yes |
| Load average | yes | no | yes |
| Clock speed | yes | yes | no |
| Disk wait, steal | yes | no | no |
| Power of the processor | yes, if it counts it | with [LibreHardwareMonitor](install.md#sensors-on-windows) | no |
| Disks: space, reads and writes | yes | yes | yes |
| Disks: how busy | yes | yes | no |
| Disks: inodes | yes | no | no |
| [Health of disks](calculations.md#disk-health) | with UDisks2 | NVMe drives, and SATA drives that Windows lets it ask | no |
| Network of the machine | yes | yes | yes |
| Network use per process | Linux 5.11 or newer, on ARM 6.4 | yes | yes, without [very short connections](calculations.md#network) |
| Temperatures | yes | NVMe drives, and around the processor on most laptops. More with [LibreHardwareMonitor](install.md#sensors-on-windows) | yes |
| Fans | yes | with [LibreHardwareMonitor](install.md#sensors-on-windows) | no |
| GPU use and memory | NVIDIA, AMD | all vendors | yes, no total memory |
| GPU temperature and power | NVIDIA, AMD | NVIDIA | no |
| Battery | yes | yes | not tried on a real one yet |
| Wear of the battery | yes, with charge cycles | yes, with charge cycles if there is one battery that counts them | not tried on a real one yet |
| Processes | yes | yes | with details only for those of your user |
| [Programs that crash](how-it-works.md#how-programs-end) | Linux 5.11 or newer | yes, also those that hang | yes, [as far as you may read the reports](how-it-works.md#how-programs-end) |
| Programs that the system ends because memory ran out | Linux 5.11 or newer | Windows ends none | no |
| Services | systemd | service control manager | launchd, without the [jobs of Apple](how-it-works.md#where-the-numbers-come-from) |
| Containers | Docker, Podman | Docker | Docker |
| Containers in the history | after [you allow it](install.md#linux) | no | yes |
| Open ports, and the connections of a process | yes | yes | yes |
| Logs | journal | event log | [the newest lines](how-it-works.md#where-the-numbers-come-from), for administrators |

`pocketop status` says what yours cannot measure, and why. [How it
works](how-it-works.md#where-the-numbers-come-from) names the source of each number.

Three numbers mean something else on Windows:

- The **disk use of a process** includes all that it reads and writes, also over the network and to other
  programs. Windows does not count them apart.
- **Memory of a process** is without what it shares with others, as in Task Manager.
- The **user of a process** of another account is what the process says itself, so it is a label and no
  proof.

On Windows and macOS, Docker runs in a virtual machine. So the processes in a container cannot be seen from
outside. The CPU and memory of the container are what Docker itself says, as in `docker stats`.

## The agent

| | Linux | Windows | macOS |
|---|---|---|---|
| Runs as | The systemd service `pocketop.service` | The service `pocketop` | The LaunchDaemon `dev.pocketop.agent` |
| Its account | `pocketop`, with four capabilities | `NT SERVICE\pocketop`, with `SeDebugPrivilege` | You, or the user of `--owner` |
| Who may use it | You and root | You and administrators | You and root |
| Local connection | `/run/pocketop/pocketop.sock` | `\\.\pipe\pocketop` | `/usr/local/var/pocketop/pocketop.sock` |
| Its log | `journalctl -u pocketop` | `C:\ProgramData\pocketop\state\agent.log` | `/usr/local/var/pocketop/agent.log` |
| [Helper](security.md#the-helper) | `pocketop-helper.service`, started when it is asked | The service `pocketop-helper` | There is none |

You are here the user who installed it. On Linux and macOS, `--owner` names another one.
[What the agent may do](install.md#what-the-agent-may-do) explains the capabilities and privileges.

## Files

| | Linux | Windows | macOS |
|---|---|---|---|
| Program | `/usr/local/bin/pocketop`, `/usr/bin` with a package | `C:\Program Files\pocketop` | `/usr/local/bin/pocketop`, or the folder of Homebrew |
| Program without the agent | `~/.local/bin/pocketop` | `%LOCALAPPDATA%\Programs\pocketop` | `~/.local/bin/pocketop` |
| Config of the machine | `/etc/pocketop/config.toml` | `C:\ProgramData\pocketop\config.toml` | `/usr/local/etc/pocketop/config.toml` |
| Your own config | `~/.config/pocketop/config.toml` | `%APPDATA%\pocketop\config.toml` | `~/.config/pocketop/config.toml` |
| Your own faces | `~/.config/pocketop/faces` | `%APPDATA%\pocketop\faces` | `~/.config/pocketop/faces` |
| History, certificate, devices | `/var/lib/pocketop` | `C:\ProgramData\pocketop\state` | `/usr/local/var/pocketop` |
| Files of the page in the browser | `~/.local/state/pocketop` | `%LOCALAPPDATA%\pocketop` | `~/Library/Application Support/pocketop` |
| Secrets from the environment | `/etc/pocketop/environment` | Use files | Use files |

The settings in the config file are the same on all systems.

## Commands that differ

Where this documentation says `sudo pocketop …`, leave out `sudo` on Windows and use a terminal that runs
as administrator.

| | Linux | Windows | macOS |
|---|---|---|---|
| Rights that a command needs | `pair` and `devices` ask for `sudo` by themselves | The terminal has to run as administrator already | As on Linux |
| `install --owner` | yes | no. Run `uninstall`, then `install` as the other user | yes |
| `install --helper` | yes | yes | no |
| `setup --docker` | yes | no | Not needed |
| `update --automatic on` | A systemd timer, not with a package | A scheduled task | no |
| End a process | Asks it to end, or forces it, or [another signal](tui.md#keys) | A program with a window is asked to close. Others can only be forced | As on Linux |
| Change the priority of a process | A number from -20 to 19 | One of five steps | As on Linux |
| Restart a service | yes | yes | yes, those of the system may need `sudo` |

## The page in the browser

[`pocketop web`](web.md) is the same page on all three. What differs is how you get in and how it stays on:

| | Linux | Windows | macOS |
|---|---|---|---|
| On this computer | Needs no link | Needs a link, which `pocketop web` opens | Needs a link, which `pocketop web` opens |
| From your other devices, with `--tailscale on` | Needs no link | Needs no link | Needs no link |
| `--always on` makes | The systemd user unit `pocketop-web.service` | An entry `Pocketop web` in the programs that start with your login | The LaunchAgent `dev.pocketop.web` |
| Its log | `journalctl --user -u pocketop-web` | None | `~/Library/Logs/pocketop-web.log` |
| Started as administrator | It refuses root | It starts, with all rights of an administrator. Do not do that | It refuses root |

Why a link: only Linux tells a program whose user is at the other end of a connection. So only there does
Pocketop [know that the browser is yours](security.md#without-a-link).

When the page shows a machine with another system, what counts is that machine: a paired Mac has no
services in the page, whatever computer runs it.

## Phones

The [app](android.md) is for Android 7 or newer, on phones, foldables and tablets. There is no app for the
iPhone. Its browser can open the page of `pocketop web` instead, over
[Tailscale](web.md#from-a-phone-or-another-computer). We have tested that less than on a computer.
