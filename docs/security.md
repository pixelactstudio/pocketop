---
title: Security
description: Who may do what, and what an attacker would find
---

[Permissions](permissions.md) is the short version: who may do what, and how to change it. This page has the
reasons and the limits.

## Who has which rights

```mermaid
flowchart TB
  tui[Interface<br/>your rights] -->|looks| agent[Agent<br/>reads, changes nothing]
  device[Paired device<br/>its own key] -->|looks, asks| agent
  agent -->|if permitted| helper[Helper<br/>full rights]
  helper -->|ends, restarts| os[Processes and services]
  tui -->|ends, restarts| os
  web[Page in the browser<br/>your rights, after a login] -->|looks| agent
  web -->|ends, restarts| os
```

- The **agent** has its own account, without the rights of an administrator. It can read a lot, so
  treat its account like that of one. [Install](install.md#what-the-agent-may-do) lists what it may
  do.
- With **access to Docker**, the agent could do anything on the machine, because Docker can. It only asks for
  the list of containers, but whoever took over the agent could do more. So it has no access until you
  [allow it](install.md#linux).
- The **interface** has your rights and no others. What you do in it, such as ending a process, never
  goes through the agent.
- Only the user who installed the agent, and administrators, can connect to it on the machine.

## Paired devices

The agent opens no port until you pair a device, or let devices in [without pairing](#without-pairing).
Then it listens in the networks that are needed for that, never on all interfaces, and never on a public
address. When nobody needs a network any more, it stops listening there. `enabled = false` under [`[remote]`](configuration.md#remote) turns all of this off, and only an
administrator can change that. While it is on, any program that you run can pair a device that may look.

1. `pocketop pair` shows a QR code with the fingerprint of the certificate and a code that works once
   and expires after five minutes.
2. The device makes a key of its own, which never leaves it, and signs a random number of the agent.
3. From then on, it proves this with every connection, before the agent sends anything.

A new device may only look. To let it do more takes an administrator, because otherwise any program
you run could give itself these rights. A device with `--invite` can pass on
[what it may do itself](#letting-other-devices-in).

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
| `--invite` | [Let other devices in](#letting-other-devices-in), and remove them |

Logs can hold passwords. The agent hides them the same way as in
[command lines](history.md#passwords-in-command-lines), and a search only finds what is shown. That
is still a guess, so give this right only to your own devices. Remote access, `commands` and secrets
can only be changed in the config file.

[Device protocol](protocol.md) has all details.

### Letting other devices in

A device with `--invite` can show a machine to another of your devices, and take a lost one out. It can:

- list the devices, with their names, rights and when they were last connected
- get a code that lets one device in, with at most its own rights, this one too, in the networks that it
  uses itself. The code replaces one that was not used
- remove a device that may do no more than it

It cannot change the rights of a device, not even its own, remove one that may do more, or remove one
that is in [without pairing](#without-pairing). Codes and removals are recorded.

A device that it let in stays when it is removed itself. So after you lose a phone or a computer with
this right, look through the list of devices. Give the right only to your own devices.

### Without pairing

[`[people]`](configuration.md#people) in the config file names people whose devices get in without a
code. `sudo pocketop devices trust` writes your own Tailscale account there.

- Tailscale says whose a device is. The agent asks `tailscale whois` for each such connection, again
  every 5 minutes, and ends the connection when the answer changes. This only counts for what comes in on
  the interface of Tailscale. A device with tags is nobody's.
- The device still has a key of its own, and signs with it as a paired one does.
- It may only look, unless `may` says more.
- The agent writes nothing about it into its list of devices. That it got in, and what it changes, is
  recorded as for a paired one.
- While somebody is named, the agent listens in Tailscale, also without a paired device.

So you trust Tailscale, and whoever manages your tailnet, to say whose a device is. Every user and every
program of such a device can get in, and do what `may` says. With `invite` there, it can also pair devices
that stay when the section is gone.

## The page in the browser

[`pocketop web`](web.md) shows this computer and the machines that you add to it on a page in the
browser. It runs with your rights, and only while you run it, or from your login on after
[`pocketop web --always on`](web.md#keep-it-on). It listens on `127.0.0.1`, so other machines cannot
reach it, unless you [let Tailscale pass it on](#a-proxy-in-front). The page loads nothing from other
servers.

On Linux and macOS, it refuses to run as root. On Windows it does not: started in a PowerShell that runs
as administrator, the page has the rights of an administrator on this computer. So do not start it there.

### Who can log in

You, on your own devices [without a link](#without-a-link). And whoever opens a link of `pocketop web`
first. On macOS and Windows, `pocketop web` gives one. On Linux, it does with
[`--link`](web.md#who-needs-a-link). A link works once and for five minutes, and the browser gets a login
for it. To make a link, `pocketop web` writes into a file that only you can read, so another user of the
computer cannot make one.

There is one kind of login. Whoever has it may look, read logs, end processes, restart services, change
alert rules, receivers, quiet hours, what is recorded and usage data, and add, rename and remove machines.
Where this browser may, it can also remove devices and let others in, which stay when the login has ended.
And it can use your [SSH keys](#over-ssh). So give a link only to people whom you would let use your
computer.

A login does not end by time, unless you set [`sign_in_lasts`](configuration.md#web) in your config file,
such as `"30d"`. It does not end when `pocketop web` starts again. It ends with **Sign out** in the page,
which also closes its open connections, or when its file is deleted. The file keeps 50 logins, and a new
one pushes out the one that was not used for the longest time. In a browser that is not yours, sign out
when you are done.

With `sign_in_lasts`, the login from a link ends that long after the sign-in, however much it is used, and
its open connections end within a minute. A change applies at once, also to who is signed in already. A
login from before Pocketop noted the time of a sign-in counts as ended. While the config file has a
mistake, no such login works, and the page keeps it for later. The logins of
[your own devices without a link](#without-a-link) do not end this way, and neither does that of a link
that you open in a browser that the server knows as yours.

Your own rights stay the limit: on this computer the page can change nothing that you cannot change with
`pocketop` yourself. Of what is recorded, it can only change the quiet hours there, because the rest takes
an administrator. It can remove devices from this computer and let another one look, as `pocketop` can for
you. The page cannot force a process to end, or change the rights of a device.

Other websites cannot use the page, because the server refuses a login, a change or a live connection from
any other address. It takes at most 640 connections at once, of them 512 live ones, and 4 for each other
machine.

### Without a link

The server gives a login without a link to you only, in two cases.

**Your other devices, through Tailscale.** `--tailscale on` notes the address of the page and the account
that this computer has in Tailscale. Tailscale names the account of the device that asks, in a header of
each request. It removes that header from what the device sends, so nothing on the device can make it up.
The server wants all of this: HTTPS, the noted address, the noted account, not through Funnel, and not from
this computer. A device with a tag has no account. On Linux, only root and your own user may pass such a
request to the server, so another user of this computer cannot make the header up either.

**This computer, on Linux.** The browser has to run as the same user as `pocketop web`. Linux says which
user has each connection. A request that says that something passed it on does not count. On macOS and
Windows, you need a link on the computer itself.

A login that you get without a link works only for your own requests: whoever reads it cannot use it.
The same holds for the login from a link that you open in a browser that the server knows as yours.

What this does not protect:

- Whoever uses a device that is signed in to Tailscale as you gets in and can change things: end your
  programs, silence alerts, use the rights that other machines gave this computer, and log in
  [over SSH](#over-ssh) with your keys. So do not use
  `--tailscale on` if you share a computer or phone account that is signed in to Tailscale as you. Remove a
  lost device from your tailnet at once.
- On Linux, every program that runs as you on this computer can use the page, not only your browser. On
  this computer that gives it nothing that it could not do itself. On paired machines it gets the rights
  that those gave, so give only the rights that you need.
- A proxy or port forwarder that you run as yourself in front of the page can make others look like you,
  and they can then do everything the page can. This is so when it uses the name `127.0.0.1` or
  `localhost` and adds no `X-Forwarded-For`, or when it passes headers on as a client sends them. Do not
  put one there. The same holds for Tailscale in its userspace networking mode, run as you.
- On macOS and Windows, the server cannot see who connects on this computer. After `--tailscale on`, another
  user or program there can claim to be Tailscale, and then may change things too. So use `--tailscale on`
  there only if you trust the other users and the programs of that computer.

To end it for your other devices, run `pocketop web --tailscale off`. On this computer it lasts as long as
`pocketop web` runs.

### On a computer that you share

- When `pocketop web` opens the browser with a link, the link is in the arguments of the program that opens
  it. On Linux, this happens only with `--link`. Other users of the computer can read the arguments in the
  list of running programs, and whoever uses the link first gets the login. `pocketop web` then says
  `Signed in: …`, and your browser cannot use the link. Use `--no-open` and copy the link yourself. If
  somebody else used it, [end all logins](#end-all-logins).
- On macOS and Windows, while `pocketop web` is not running, another user can take its port. If you open
  the address then, that user can read the login of your browser, and use it later with everything it may
  do. `--always on` makes this much harder, because it takes the port as soon as you log in. Sign out in the
  page when you are done, and do not use `pocketop web` on a computer whose other users you do not trust.
  On Linux, such a login is worthless to them, unless it came from a link in a browser that the server did
  not know as yours.
- A user who takes the port can also leave a page or a program in your browser, such as a service worker.
  It stays at the address after your `pocketop web` is back. There it can sign in as you without a link, or
  get your next link instead of the page, and then do everything the page can. Pocketop removes such a
  program when you open a link, but only after that first one. So when something else than Pocketop has
  shown up at the address, delete the data of that address in the settings of your browser at once.
  `--always on` keeps the port while you are logged in, so that nobody else can take it.

### End all logins

Stop `pocketop web`, delete `web.json` from [the folder below](#what-is-kept-where) and start it again.
With `--always on` or `--tailscale on`, run `pocketop web --always off` first, and the command that you
used again after it. Every browser that needs a link then needs a new one, and your own devices sign in
again by themselves. Do this when somebody else used one of your links.

### What is kept where

| Where | What |
|---|---|
| `web.json` | Links that are not used yet and logins, only as their SHA-256 hashes, when each login signed in, and a random key by which a second `pocketop web` knows the first one |
| `web-machines.json` | For each other machine: its name, its addresses, the fingerprint of its certificate, the key of this computer for it, and where SSH reaches it. Also whether this computer is hidden. No password |
| `web-always` | The port and process of the page that starts with your login |
| `web-tailscale` | The HTTPS address at which Tailscale passes the page on, your account in Tailscale, the addresses of this computer there, and the port of the page |
| The browser | Its login, the alerts that you ignore, and your price of electricity |

The files are in `~/.local/state/pocketop` on Linux, or in `$XDG_STATE_HOME/pocketop`, in
`~/Library/Application Support/pocketop` on macOS, and in `%LOCALAPPDATA%\pocketop` on Windows.
`POCKETOP_STATE` moves them. Only you can read `web.json` and `web-machines.json`, and on Windows also
administrators and the system. `pocketop uninstall` leaves these files.

`--always on` also makes a systemd user unit, a LaunchAgent or an entry for your Windows login: your own,
run as you, and never as root or in the agent. `--always off` removes it. So does `pocketop uninstall`, for
the user who runs it through `sudo`, or on Windows for the account that runs it. It does not touch what is
in your folders as root, but lets a program that runs as you do it. Other users remove theirs themselves.

### Paired machines

To another machine, `pocketop web` is a paired device, like a phone, or one that is in
[without pairing](#without-pairing). It accepts only the certificate from the pairing link. A machine that
you add from your Tailscale has no link, so the page takes the certificate that answers at the first
contact, at an address that Tailscale names, and accepts only that one from then on. The machine decides
what the page may do there. The command of **Add a machine** gives all rights, unless you switch some off,
and whoever is signed in to the page gets them.

Whoever gets `web-machines.json` can connect to your paired machines with the rights of this device.
Removing a machine in the page only forgets it on this computer. So that a paired machine refuses the key
too, run `pocketop devices revoke` there.

### Over SSH

For a machine over SSH, `pocketop web` runs the `ssh` of your computer, as you, with your SSH config, keys
and known hosts, and `pocketop api` as the command there. Nothing listens on the other machine for it.

- The page may do there what that account may do, except force a process to end and change the rights of
  devices. Whoever is signed in can try any server with your keys.
- A server is only `[user@]host[:port]`, made of letters, digits, `.`, `_` and `-`, and no part starts
  with `-`. So it cannot become an option or a second command.
- When `ssh` asks something, such as a password or whether to trust a host key, it starts `pocketop` to
  ask. That passes the question to `pocketop web` over a port on `127.0.0.1` that is made for this one
  login, with a token that only the two have. `pocketop web` shows it in the page.
- A password or passphrase that worked stays in the memory of `pocketop web` until that ends or you remove
  the machine, and is used again for the next connection, also of another browser that is signed in.
  **Sign out** does not forget it. It is never written to a file or a log, and is in no list of processes.
- A machine over SSH that says it is one that you have already is joined with it when that is proven.
  `pocketop web` asks both when their agent started, to the millisecond, which a machine only tells those
  whom it lets in. When it cannot compare, such as while the other one is off, you are asked, because what a
  machine says about itself proves nothing. After a no, it stays in the list on its own until it is proven. A
  certificate that is pinned stays, whatever it says.

### A proxy in front

[`pocketop web --tailscale on`](web.md#from-a-phone-or-another-computer) lets Tailscale pass the page on to
your tailnet. Pocketop sets up no other way in: `pocketop web` still listens on `127.0.0.1` only. Tailscale
passes on two ports: the page with HTTPS, and plain HTTP for the short name of the computer.

The page is never given over plain HTTP. When Tailscale is off on a device, somebody in its network can
answer for a short name such as `atlas`. Over HTTP, their page would have the same address as yours, and
could read the login or leave a script in the browser. So over plain HTTP the server only says where HTTPS
is, at the long name, for which nobody else can get a certificate.

Whoever reaches the page can load it and see the version of Pocketop, but only you get in
[without a link](#without-a-link). On Linux, a browser on this computer that opens the page through
Tailscale is sent to `127.0.0.1`.

`tailscale funnel` would open the page to the whole internet, so do not use it. `--tailscale on` refuses
when Funnel is already on for one of the ports.

Tailscale keeps passing the ports on while the page does not run, such as after a restart before you log
in. Whatever program has the port of the page then is what your tailnet reaches. If another user of the
computer runs it, a browser that opens the page then also gives it the stored login. With a login from a
link, that user can later do everything the page can. `pocketop web --tailscale off` and `--always off`
end that.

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
- `github.com`, for the look for a new version, each time you open the app. An update is only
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
small service does that. It is only there after `pocketop install --helper`, or after you say yes when
`pocketop pair` or `pocketop devices` asks for it.

The helper only listens to the agent, and checks each request again. It refuses:

- Pocketop itself, and the first processes of the system
- systemd, D-Bus and user sessions, and their counterparts on Windows
- Services that are not in the list of services, or are stopped. One that failed can be restarted

On Linux it cannot reach the network, and starts only when it is asked.

## LibreHardwareMonitor

With `libre_hardware_monitor = true` under [`[sensors]`](configuration.md#sensors), which is off by default, the
agent on Windows asks port 8085 of its own machine for sensors. It believes whatever program answers there, so
another user of the machine could show you wrong temperatures. It gets nothing else from it and sends nothing to
it. [Sensors on Windows](install.md#sensors-on-windows) says what to know about the program itself.

## What leaves the machine

Nothing of what Pocketop records, until you add a receiver, a heartbeat or a paired device, let devices
in [without pairing](#without-pairing), or put [a proxy in front of the page in the browser](#a-proxy-in-front). Then only messages go to that receiver,
requests to that address, and data to that device or through that proxy. A phone also asks for data
[while its app is closed](#the-android-app).

Two things go to the makers of Pocketop, or come from them, and both can be turned off:

- [Usage data and crash reports](telemetry.md). They never hold names of processes or machines, command
  lines or IP addresses. Where the law wants it, nothing is sent before you agree.
- The look for a new version. Once a day, the agent asks GitHub for the version of the newest release. The
  [Android app](android.md#update) does so each time you open it. It sends nothing about the machine or about you, not even its own version. As with every website, GitHub
  sees your internet address. `check = false` under [`[updates]`](configuration.md#updates) turns it off
  for the agent, and **Settings**, **Updates** for the app.

The agent cannot install an update, because it may not change the system. `pocketop update` downloads
the release from GitHub over HTTPS and compares its checksum, the same way as the install script. With
`--automatic on`, a timer of the system does this every night with full rights. Then whoever can
publish a release of Pocketop can run programs on your machine, so it is off unless you turn it on.

One thing can go further: when somebody opens a list of remote addresses on a device, the agent asks
the resolver of the machine for the names of these addresses. It does so only for addresses that this
machine has talked to, so a device cannot explore your private network with it. For its own computer, the
page in the browser asks for such names with your rights, as the terminal interface does. The resolver may pass that on to the
DNS server of your network, as with every name that a program on the machine looks up.
