---
title: Security
description: Who may do what, and what an attacker would find
---

## Who has which rights

```mermaid
flowchart TB
  tui[Interface<br/>your rights] -->|looks| agent[Agent<br/>reads, changes nothing]
  device[Paired device<br/>its own key] -->|looks, asks| agent
  agent -->|if permitted| helper[Helper<br/>full rights]
  helper -->|ends, restarts| os[Processes and services]
  tui -->|ends, restarts| os
```

- The **agent** has its own account, without the rights of an administrator. It can read a lot, so
  treat its account like that of one. [Install](install.md#what-the-agent-may-do) lists what it may
  do.
- The **interface** has your rights and no others. What you do in it, such as ending a process, never
  goes through the agent.
- Only the user who installed the agent, and administrators, can connect to it on the machine.

## Paired devices

No port is open until you pair a device. Then the agent listens in the network that you chose for it,
never on all interfaces, and never on a public address. When no device needs a network any more, it stops
listening there. `enabled = false` under [`[remote]`](configuration.md#remote) turns all of this off, and only an
administrator can change that. While it is on, any program that you run can pair a device that may look.

1. `pocketop pair` shows a QR code with the fingerprint of the certificate and a code that works once
   and expires after five minutes.
2. The device makes a key of its own, which never leaves it, and signs a random number of the agent.
3. From then on, it proves this with every connection, before the agent sends anything.

A new device may only look. To let it do more takes an administrator, because otherwise any program
you run could give itself these rights.

What a device changes, and what it tries without the right to, is recorded in the history and in the
log of the system. In the history it stays for at least 30 days, whatever `events` says, so a device cannot hide what it did
with a shorter time. When a device turns the history off, that is the last thing in it. From then on,
what devices do is only in the log of the system.

| Right | The device can |
|---|---|
| none | See what the machine does and did, with the open files and connections of each process |
| `--kill`, `--services` | End processes and restart services, through the [helper](#the-helper) |
| `--alerts` | Change alert rules, receivers and the quiet hours. So it can silence alerts, and make the machine send messages to any address |
| `--logs` | Read the log of the whole system |
| `--settings` | Change what is recorded and for how long, and so delete history. Not the quiet hours |

Logs can hold passwords. The agent hides them the same way as in
[command lines](history.md#passwords-in-command-lines), and a search only finds what is shown. That
is still a guess, so give this right only to your own devices. Remote access, `commands` and secrets
can only be changed in the config file.

[Device protocol](protocol.md) has all details.

## The page in the browser

`pocketop web` runs with your rights, and does not run as root. It runs only while you run it, or from
your login on after [`pocketop web --always on`](commands.md#always-on). It listens on `127.0.0.1`, so
other machines cannot reach it. The page shows this computer and the machines that you pair with it.

What a browser may do depends on when it signed in:

| Login | May |
|---|---|
| Made before this `pocketop web` started | Look, without logs |
| Made while it runs | Also read logs, and add, rename and remove machines |
| Made with a link from `pocketop web --control` | Also end processes, restart services, and change alert rules, receivers and what is recorded |

The last two end when `pocketop web` stops, and the right to change things already 12 hours after the
sign-in: open a new link from `--control` then. With `--always on`, it stops only when the computer
restarts, Pocketop is updated, or you log out (on Linux with linger, not even then), so reading logs and
adding machines can last for weeks. Sign out in the page when you are done. Your own rights stay the limit: on this computer the page
can change nothing that you cannot change with `pocketop` yourself. Pairing other devices, their
rights and the usage reports cannot be changed from the page.

- Each browser signs in once, with a link that works once and for five minutes. The computer keeps only
  hashes of these codes and of the logins, in a file that only you can read. **Sign out** in the page
  ends a login and its open connections.
- Other websites cannot use the page, because the server refuses a login, a change or a live connection
  from any other address.
- When `pocketop web` opens the browser itself, other users of this computer can read the link in the
  list of running programs, and whoever uses it first gets the login. `pocketop web` then says
  `Signed in: …`, and your browser cannot use the link. On a computer that you share, use `--no-open`
  and copy the link yourself.
- On a computer that you share, also sign out when you are done. While `pocketop web` is not running,
  another user can take its port, and would get the login of your browser if you open the address then.
  Such a login can look at this computer and your paired machines, without logs, and nothing more.

`--always on` makes a systemd user unit, a LaunchAgent or an entry for your Windows login: your own, run
as you, and never as root or in the agent. `--always off` removes it. So does `pocketop uninstall`, for the
user who runs it through `sudo`, or on Windows for the account that runs it. It does not touch what is in
your folders as root, but lets a program that runs as you do it. Other users remove theirs themselves.

A proxy in front, such as [`tailscale serve`](commands.md#from-another-device), changes who can reach the
page: `pocketop web` still listens on `127.0.0.1` only, and the proxy passes it on. Whoever reaches the
proxy can load the page and see the version of Pocketop, but cannot sign in without a link. A login has the
same rights on every way. `tailscale funnel` would open the page to the whole internet, so do not use it.

To another machine, `pocketop web` is a paired device, like a phone. It accepts only the certificate
from the pairing link. The machine decides what it may do there: only look, until an administrator
allows more. It never gets more than the login of the browser may do.

`pocketop web` keeps a key for each of these machines, in a file that only you can read. Whoever gets
that file can connect to them with the rights of this device. Removing a machine in the page only
forgets it on this computer. So that the machine refuses the key too, run `pocketop devices revoke`
there.

## The Android app

The app connects while it is open. It also connects when it is closed, if you turned on its
notifications or have one of its widgets on the home screen, for at most half a minute, and only to
your machines. For notifications, it asks for alerts every 15 minutes. For widgets, it reads the values
as often as you choose. With **Only when I open the app** and without notifications, it connects only
after a tap on the time of a widget. It uses the same key and the same check of the certificate then.

It has no account. Google is not involved in its notifications, because the phone fetches them
itself. Besides your machines, it talks only to two others, and each has its switch in the settings:

- `pocketop.damnlabs.com`, for [usage data and crash reports](telemetry.md): once a day it asks in which
  country the phone is, which carries nothing about the phone, and it sends what you allowed. With both
  switches off, it asks and sends nothing.
- `github.com`, for the look for a new version, once a day while the app is open. An update is only
  downloaded when you tap on it, and Android asks before it installs it.

- What the app keeps of your machines, such as the last values and alerts, is in its private folder
  on the phone. It is not part of backups, and does not move to a new phone. It is gone when you
  remove a machine.
- A phone that hides sensitive content on the lock screen only says that there is an alert. The settings
  of Android decide that, and can also keep notifications off the lock screen. To ignore an alert from
  there, the phone has to be unlocked.
- **Lock with fingerprint** asks when the app starts and after a minute away, or as soon as you choose.
  To turn it off or to make it later, it asks as well. With it, the list of recent apps shows no picture
  of the app, which **Hide in recent apps** can change. On Android 12 and older, that also forbids
  screenshots, and newer versions still allow them. The lock keeps out somebody
  who holds your unlocked phone. It does not encrypt anything, and the widgets and notifications stay
  visible.

## The helper

The agent talks to the network, so it cannot end processes or restart services itself. A second, very
small service does that. It is only there after `pocketop install --helper`.

The helper only listens to the agent, and checks each request again. It refuses:

- Pocketop itself, and the first processes of the system
- systemd, D-Bus and user sessions, and their counterparts on Windows
- Services that are not in the list of services, or are stopped. One that failed can be restarted

On Linux it cannot reach the network, and starts only when it is asked.

## What leaves the machine

Nothing of what Pocketop records, until you add a receiver, a heartbeat or a paired device. Then only
messages go to that receiver, requests to that address, and data to that device. A phone also asks for data
[while its app is closed](#the-android-app).

Two things go to the makers of Pocketop, or come from them, and both can be turned off:

- [Usage data and crash reports](telemetry.md). They never hold names of processes or machines, command
  lines or IP addresses. Where the law wants it, nothing is sent before you agree.
- The look for a new version. Once a day, the agent asks GitHub for the version of the newest release, and
  so does the [Android app](android.md#update). It sends nothing about the machine or about you, not even its own version. As with every website, GitHub
  sees your internet address. `check = false` under [`[updates]`](configuration.md#updates) turns it off
  for the agent, and **Settings**, **Updates** for the app.

The agent cannot install an update, because it may not change the system. `pocketop update` downloads
the release from GitHub over HTTPS and compares its checksum, the same way as the install script. With
`--automatic on`, a timer of the system does this every night with full rights. Then whoever can
publish a release of Pocketop can run programs on your machine, so it is off unless you turn it on.

One thing can go further: when somebody opens a list of remote addresses on a device, the agent asks
the resolver of the machine for the names of these addresses. It does so only for addresses that this
machine has talked to, so a device cannot explore your private network with it. The resolver may pass that on to the
DNS server of your network, as with every name that a program on the machine looks up.
