---
title: Permissions
description: What each part of Pocketop may do, what takes an administrator, and how to allow or forbid it
---

This page answers "may it do that?". [Security](security.md) explains why it is built like this, and what an
attacker would find.

Three rules cover most of it:

1. **The service only looks.** The agent records and changes nothing on your machine.
2. **What you do, you do with your own rights.** In the terminal and in the browser, Pocketop can do nothing
   that you could not do without it.
3. **Other devices may only look,** until an administrator of the machine allows more.

```mermaid
flowchart TB
  you[You, at the machine] -->|your own rights| os[Processes and services]
  you -->|look| agent[Agent<br/>may read, not change]
  device[Phone, or the page of<br/>another computer] -->|look, always| agent
  device -->|more, if allowed| agent
  agent -->|only with the helper| helper[Helper<br/>full rights, two jobs]
  helper --> os
```

## Who may use it

| Who | May | How to change it |
|---|---|---|
| The user who installed the agent | See everything that it records, and pair devices that may look | `sudo pocketop install --owner <user>`. On Windows, uninstall and install as the other user |
| Administrators and root | The same, and everything below | |
| Other users of the machine | Use the interface without history and alerts | Only one user can have the agent |
| A paired device | Look, and [what you allowed](#rights-of-a-device) | `pocketop devices` |
| Devices of a person in [`[people]`](configuration.md#people) | Look, and what `may` says | The config file |
| A browser that is signed in to `pocketop web` | [All that the page can do](web.md#what-the-page-may-do) | [End its login](security.md#end-all-logins) |

## What takes an administrator

On Linux and macOS, that is `sudo`. On Windows, use a terminal that was opened with **Run as
administrator**.

| To | Administrator | Command |
|---|---|---|
| Open the interface, the page or a face | no | `pocketop`, `pocketop web` |
| See history and alerts | no, as the user who installed it | |
| Change alert rules and receivers in the interface | no | Tab `7` |
| Change your own look and the settings of the page | no | [Your own config file](configuration.md#which-file) |
| Pair a device that may only look | no | `pocketop pair` |
| Take rights from a device, or remove it | no | `pocketop devices` |
| Turn usage data on or off | no | `pocketop telemetry off` |
| Install, update, start, stop or remove the agent | yes | `sudo pocketop install` |
| Change the config file of the machine | yes | `sudo nano /etc/pocketop/config.toml` |
| Change what is recorded, and for how long | yes | The same file |
| Give a device a right | yes | `sudo pocketop devices allow` |
| Let your Tailscale devices in without pairing | yes | `sudo pocketop devices trust` |
| Give the agent access to Docker | yes | `sudo pocketop setup --docker` |
| Install the helper | yes | `sudo pocketop install --helper` |
| End a process of another user, or restart a service of the system | yes | `sudo pocketop`, then `x` or `R` |

## Rights of a device

A device is a phone with the app, or [`pocketop web`](web.md) on another computer. Each right is separate:

| Right | When pairing | Later | Without it, the device cannot |
|---|---|---|---|
| End processes | `--allow-kill` | `--kill` | End any process. Also needs the [helper](#the-helper) |
| Restart services | `--allow-services` | `--services` | Restart any service. Also needs the helper |
| Change alerts | `--allow-alerts` | `--alerts` | Change rules, receivers and quiet hours |
| Read the log | `--allow-logs` | `--logs` | See the log of the system, which can hold passwords |
| Change what is recorded | `--allow-settings` | `--settings` | Change the recording, or turn usage data on |
| Let others in | `--allow-invite` | `--invite` | [Show the machine to your other devices](security.md#letting-other-devices-in), or remove one |

```sh
pocketop devices                             # a menu: pick a device, switch its rights
pocketop devices list                        # who may do what
pocketop devices allow "Pixel 9" --logs      # one right more
pocketop devices allow "Pixel 9" --only      # back to looking
pocketop devices revoke "Pixel 9"            # out
```

A change counts at once: the agent ends the connection, and the device comes back with its new rights. What a
device changes, and what it tries without the right, is in the [history](history.md#what-is-recorded).

**Looking is a lot already.** Every device sees the processes with their command lines, users and open files, the
addresses that programs talk to, and the whole history. Pair only your own devices.

To keep all devices out, whatever was paired: `enabled = false` under [`[remote]`](configuration.md#remote).

## What the agent may do

| System | Account | Extra rights | For |
|---|---|---|---|
| Linux | `pocketop`, nobody can log in with it | `CAP_DAC_READ_SEARCH`, `CAP_SYS_PTRACE` | Disk use, ports and files of the processes of others, the journal, the power of the processor |
| | | `CAP_BPF`, `CAP_PERFMON` | Network use per process, and how programs ended |
| Windows | `NT SERVICE\pocketop`, without a password | `SeDebugPrivilege` | Command lines and disk use of processes of other accounts |
| | | Performance Log Users, and one event provider | Graphics cards, and network use per process |
| macOS | You | None | |

It can write only into [its own folder](platforms.md#files). [Install](install.md#what-the-agent-may-do) says
how to take rights away on Linux, and what is missing then.

### Docker

Whoever may talk to Docker controls the machine. So on Linux the agent has no access until you say yes at the
[first start](install.md#the-first-start) or run `sudo pocketop setup --docker`. Without it, the agent records no
containers. The interface still shows them when your own user may use Docker.

[Containers](install.md#linux) says how to take it away again.

### The helper

The agent talks to the network, so it may not end or restart anything. The
[helper](security.md#the-helper) does that for devices with the right to it. It is a second service with full rights
and two jobs, listens only to the agent, and leaves alone what the system needs to run. It is only there after
you said yes to it, and there is none on macOS. `sudo pocketop uninstall` removes it with the agent.

## The page in the browser

[`pocketop web`](web.md) runs as you. Whoever is signed in may do there all that you may do in it, on this
computer with your rights, and on other machines with the rights that those gave to this computer. There is no
login that may only look. To give somebody a view without rights, pair their own device instead.

[Who needs a link](web.md#who-needs-a-link) says who gets in without signing in.

## The Android app

| Permission of Android | For | Asked |
|---|---|---|
| Camera | The QR code. You can paste the link instead | When you scan |
| Notifications | Alerts, and the progress of an update | When you turn them on |
| Install unknown apps | [Updating itself](android.md#update) | At the first update |

It needs no account. What the phone may do on a machine is a [right of the device](#rights-of-a-device), not a
permission of Android.

## AI agents and scripts

A program that you start, such as a script, a face or an [AI coding agent](ai-agents.md#what-you-should-know),
has your rights when it uses `pocketop`. It can look, and through `pocketop api` also end your processes and
change alert rules. It cannot give rights to a device.
