---
title: In the browser
description: How to open the page of `pocketop web`, what it shows, and what it may do
---

`pocketop web` shows your machines on a page in the browser, live, with their history, processes,
services and alerts. The page is part of the program, so there is nothing else to install. Only this
computer can reach it, until you [let your other devices in](#from-a-phone-or-another-computer). There is
no account and no server of ours in between, and the page loads nothing from the internet.

## Which command do I need?

| I want to | Command |
|---|---|
| Look now, on this computer | `pocketop web` |
| Have it always there, on this computer | [`pocketop web --always on`](#keep-it-on) |
| Open it on my phone, tablet or laptop | [`pocketop web --tailscale on`](#from-a-phone-or-another-computer) |
| See a server on this computer | `pocketop web` here, then [**Add a machine**](#add-a-machine). The server needs no page of its own |
| Let the page itself run on a server | [`--tailscale on`](#from-a-phone-or-another-computer) there, or [a tunnel](#through-an-ssh-tunnel) |
| Sign in another browser or person | [`pocketop web --link`](#who-needs-a-link) |
| Use another port | `pocketop web --port 9000`, or [`port`](configuration.md#web) to keep it |
| Stop all of it | `pocketop web --always off` |

One page shows all your machines, so run it on the computer where you sit, not on each server. The servers only
need Pocketop with its agent.

## Open it

```sh
pocketop web
```

On Linux, it prints the address `http://127.0.0.1:7678`, opens it in your browser and runs until you
press Ctrl-C. On macOS and Windows, it prints and opens [a link](#who-needs-a-link) instead. Run it as
yourself, not with `sudo`.

| Command | Does |
|---|---|
| `pocketop web --no-open` | Only prints the address or the link, and opens no browser |
| `pocketop web --link` | Also gives [a link](#who-needs-a-link), for a browser that Pocketop cannot recognise as yours |
| `pocketop web --port <port>` | Uses another port than 7678 |

To keep another port, to open no browser or to end sign-ins after a time, use the
[`[web]` section](configuration.md#web) of your own config file, `~/.config/pocketop/config.toml`, or
`%APPDATA%\pocketop\config.toml` on Windows:

```toml
[web]
port = 9000             # --port wins over it
open = false            # the same as --no-open
sign_in_lasts = "30d"   # or "never", the default
```

No browser opens where there is no screen for it, such as over SSH. Copy the address or the link then.

Without the agent, the page shows this computer live, but no history, no alerts and no network use per
process.

## Who needs a link

Your own devices need no sign-in. Open the address, and that is all:

| Where | Address | No link when |
|---|---|---|
| This computer, on Linux | `http://127.0.0.1:7678` | The browser runs as the same user as `pocketop web` |
| Your other devices, after [`--tailscale on`](#from-a-phone-or-another-computer) | Such as `atlas:7678` | The device is signed in to Tailscale with the same account as this computer |

Every other browser needs a link:

- a device of somebody else,
- a browser of another user of this computer,
- on this computer, when it runs macOS or Windows, because Pocketop cannot see there who connects,
- on your other devices, when this computer or that device has a tag in Tailscale. Servers often have one.

`pocketop web --link` gives a link for this computer, and `pocketop web --tailscale on --link` one for
the Tailscale address, also as a QR code. On macOS and Windows, `pocketop web` gives one without
`--link`. So does `--tailscale on` on a computer with a tag.

A link signs one browser in. It works once, for five minutes, and the browser stays signed in until
**Sign out**, or for as long as [`sign_in_lasts`](configuration.md#web) says. Whoever opens it can do
[everything the page can](#what-the-page-may-do), so give it only to people whom you would let use your
computer. While `pocketop web` already runs, the command only gives a link for it.

[Security](security.md#without-a-link) says how Pocketop knows that a device is yours, and what that
does not protect.

## What you see

### All machines

The first page lists this computer and your other machines. Each has its processor use over the last
hour, day or week, its memory, fullest disk, network, temperature and uptime. Move the pointer over a
graph, or use the arrow keys, to read all machines at the same moment.

| At the top | Does |
|---|---|
| **Add a machine** | [Adds another one](#add-a-machine) |
| **Show on another device** | [One code for your machines](#show-on-another-device) |
| The bell | Shows what is firing on all machines |
| **Find a machine**, or `/` | Filters the list, when there is more than one |
| The settings button | Opens the [settings of this browser](#settings-of-this-browser) |

With more than one machine, **Compare** shows them in a table that sorts by any column.

### One machine

| Tab | Shows |
|---|---|
| **Overview** | A live graph of the processor, memory, network, disks or graphics card, the other measurements and the busiest programs. Each measurement has a page of its own, with temperatures, power, battery and how worn it is, and each disk |
| **History** | Graphs of up to a year, events, records, and who used what by app, user, service, container or address. Click a moment in a graph to see what ran then |
| **Running** | Processes, as programs, as families or one by one, services, containers, open ports and the log |
| **Alerts** | What is firing and why, past alerts, rules, and receivers with the quiet hours |
| **Settings** | [The settings of that machine](#settings-of-a-machine): its name and connection, what it records, and what it is |

A machine [over SSH](#over-ssh) that asks for something says **Answer** in the list.

- **Live**, at the top, opens the night watch: a black screen with the processor use and what happened
  since you opened it. It keeps the screen on, if the browser can.
- The name of the system opens **About**, under **Settings**.
- **Alert me**, on the page of a disk, a program or a service, opens a rule that is already filled in.

**Alerts** has four lists: **Now**, **Past**, **Rules** and **Receivers**, where the quiet hours are
too. **Now** has what is firing, and the value and limit of the rules. Click an alert to see how long it
has fired, its graph or log lines, what ran then and who gets a message. A wide window shows the first
alert right away.

You can ignore an alert that is firing: until it changes, for a day or always. That is only for this
browser. The rule still fires, and receivers still get their messages. The alert stays in **Now**, marked
**Ignored**. To bring it back, open it, or look in **Past**.

The page shows alerts only while it is open, and sends no notifications. To get a message when you are
away, add a [receiver](alerts.md#receivers).

### Settings of a machine

| Page | Shows |
|---|---|
| **General** | The name of another machine on this page, its connection with **Connect again**, what it sends as usage data, what this browser may do there and how to change that, and **Remove this machine**, or for this computer **Hide from this page**. It is there when the machine does not answer too |
| **Recording** | What the machine records, for how long it keeps it and how often it reads. Change it here, or see [the lines for its config file](#change-the-recording-in-the-config-file) |
| **About** | The hardware and the network, Pocketop on that machine, and what it cannot measure |

### Settings of this browser

The button at the top right opens them. All but the sign-in stays in this browser.

| Setting | Does |
|---|---|
| Theme | Follows the system, or is always dark or light |
| Temperature | Shows temperatures in °C or °F, everywhere but under **Alerts** |
| Price of 1 kWh | Shows on the page **Power** what the energy costs. You can also set it there |
| Your devices | Opens [Devices](#devices) and [Show on another device](#show-on-another-device) |
| Sign out | Ends the login of this browser. It is not there where you [need no link](#who-needs-a-link) |

## Add a machine

Click **Add a machine**. These are the ways:

| To connect | It needs | What this browser may do there |
|---|---|---|
| [Your machines in Tailscale](#from-your-tailscale-and-ssh-config) | Tailscale on both with the same account, the agent there, and once `sudo pocketop devices trust` there | Look, or what [`[people]`](configuration.md#people) says |
| Local network, [with a link](#with-a-link) | The agent there, and `pocketop pair` | What you choose when pairing |
| Another private network, such as WireGuard | The same, with `pocketop pair --network wg0` | The same |
| [SSH](#over-ssh) | `pocketop` there, and an account that `ssh` gets into | What that account may do |
| [A link from another device](#show-on-another-device) | A device that is in already and may let others in | What that device gives, at most its own rights |

The [Android app](android.md) always pairs with a link, over any of the networks.

### From your Tailscale and SSH config

The page offers what it finds:

- **In your Tailscale:** your other computers, and those with tags, that are on and where something
  answers on port 7677. Click **Add**, or **Add all**. The machine has to let your devices in: run
  `sudo pocketop devices trust` there once, or say yes when `pocketop setup` asks. Otherwise the page
  shows the command. A machine is missing here when Pocketop is not installed there, or its access for
  devices is off: `sudo pocketop pair` there offers to turn it on.
- **From your SSH config:** the hosts in `~/.ssh/config`, without patterns and Git servers. **Add**
  connects [over SSH](#over-ssh).

### Over SSH

Type `server`, `me@server` or `me@server:2222` under **Over SSH**. The machine needs `pocketop` and no
open port. For its history and alerts, the account has to be one that may
[use the agent](security.md#who-has-which-rights).

When SSH asks for a password, a code or whether to trust a host key, the page shows the question. A
password [is not saved](security.md#over-ssh). With a key, none is needed: `ssh-copy-id me@server` sets
one up.

The machine is added once Pocketop has answered there. Until then it is not in your list.

A machine is in your list once, also when you add it both over SSH and from Tailscale or with a link. It is
reached at its addresses first, and over SSH when those do not answer or do not let this computer in. When an
address answers again, the page goes back to it within about a minute. The list says which way is in use,
such as **Tailscale, also SSH**, and **Settings** of the machine names them all. When Pocketop cannot tell
whether a server is a machine of your list, the page [asks](security.md#over-ssh).

### With a link

The other machine needs Pocketop with its agent, and this computer has to reach it.

1. Under **With a link**, choose what this computer may do there. All is switched on. Switch off what you
   do not want. With none, that machine only lets itself be looked at.
2. Run the command on the other machine. With all rights it is
   `sudo pocketop pair --allow-kill --allow-services --allow-alerts --allow-logs --allow-settings --allow-invite`.
   It asks how this computer reaches the machine, if there is a choice. Then it shows a QR code and a link.
3. Copy the link, paste it under **Pairing link**, and click **Add the machine**. A link with several
   machines adds all of them.

The link works once, for five minutes. To that machine, this browser is a
[paired device](install.md#paired-devices), like a phone. `pocketop devices` there lists it with the name
of this computer, followed by `, browser`.

To end processes and restart services there, that machine also needs the helper.
`pocketop devices` there offers to install it when you give one of these rights. The page connects to a machine only while the page is open and in view.

## Show on another device

**Show on another device** makes one code for several machines. Choose them, and whether the other device
may **Only look** or do **The same as this browser**. Then scan the QR code with the
[Android app](android.md), or copy the link and paste it under **Add a machine** on another computer. It
works once, for five minutes, and whoever has it gets in.

A machine takes part when it answers, has a new enough Pocketop, and lets this browser
[let devices in](security.md#letting-other-devices-in). The page says why one does not, with the command
where one helps. For this computer and machines over SSH, the code only lets a device look.

## Devices

**Settings of this browser**, **Devices** lists what gets into your machines, by name, so two devices with
the same name are one line. **Remove** takes a device out of all machines that let this browser do it. It
cannot where the device may do more than this browser, or is in
[without pairing](security.md#without-pairing). The page says where, and why.

## What the page may do

Whoever is signed in may do everything that the page can do: look, read logs, end processes, restart
services, change alert rules, receivers, quiet hours, what is recorded and usage data, send a test
message, add, rename and remove machines, and remove devices and let others in. The machine sets the
limits.

### This computer

The page acts with the rights of the user who runs it, never with more:

- It can end that user's processes, not those of other users.
- Restarting a system service usually takes an administrator, so it fails. The page then shows the
  command for a terminal.
- Of what is recorded, it can only change the quiet hours, under **Alerts**. The rest takes an
  administrator, [in the config file](#change-the-recording-in-the-config-file).
- It reads the log as that user, so on Linux you may see only a part of it.
- It can remove [devices](#devices) from this computer, and let another one look.

### Change the recording in the config file

On this computer, only an administrator may change what is recorded, and the page runs with your own
rights. The same holds for a paired machine until this browser may change it there.

1. Open the machine, click **Settings**, then **Recording**.
2. Change the fields as you want them. Nothing is saved.
3. Under **In the config file**, the page shows the lines that make these changes, and the command that
   opens the file. Change the lines that are in the file already. Each table, such as `[history]`, may
   be there only once.
4. Check the file with the command that the page shows. Pocketop reads it by itself within seconds.

The page says when lines delete older history, and when the file cannot set a value back. That is so
when a paired device chose another value, and you want the one that comes with Pocketop: in the file,
that value [counts as not set](configuration.md#from-the-app).

### Another machine

That machine decides what this computer may do there: over SSH, what the account may do, and otherwise
the rights that this computer got when you [added the machine](#add-a-machine). To change these, run on
the other machine:

```sh
pocketop devices   # pick the browser, and switch its rights on or off
```

On Windows, use a PowerShell that runs as administrator.
[Paired devices](install.md#paired-devices) lists the rights.

### Never from the page

- Forcing a process to end. **End process** only asks it to close.
- Changing the rights of a device, or giving one more than this browser has there.

### Windows and macOS

- On this computer with Windows, only a program with a window can be asked to close. Force the end of
  another one in the [terminal interface](tui.md).
- On a paired Windows machine, **End process** ends it at once, without asking it first.
- On Windows, do not start `pocketop web` in a PowerShell that runs as administrator. The page would have
  the rights of an administrator on that computer.
- A Mac shows no services, open ports or logs. A paired Mac has no helper, so the page cannot end
  processes there.

## Keep it on

```sh
pocketop web --always on     # starts the page with your login, and now
pocketop web --always off    # stops it and removes that
```

It runs as you, never as root or as part of the agent. `on` also prints the address or a link, as
`pocketop web` does. For a link later, run `pocketop web --link`. To change the port, change `port` in
[your config file](configuration.md#web) and run `--always on` again, or run it with `--port`. `--port`
wins over the file for that run: the next `on` without it goes back to the port in the file.

If Tailscale [passes the page on](#from-a-phone-or-another-computer), `off` ends that too. A new port ends
it for the old one.

| | What it makes | Where `Signed in: …` and errors go |
|---|---|---|
| Linux | The systemd user unit `pocketop-web.service` | `journalctl --user -u pocketop-web` |
| macOS | The LaunchAgent `dev.pocketop.web` | `~/Library/Logs/pocketop-web.log` |
| Windows | An entry `Pocketop web` in the programs that start with your login. No window, no administrator | Nowhere |

- On Linux, it runs while you are logged in. On a server, `loginctl enable-linger` keeps it running
  without a login.
- On Linux without systemd, `--always on` changes nothing. Let your own service manager start
  `pocketop web --no-open`.
- On macOS, if you are not logged in at the desktop, such as over SSH, it starts with your next login
  there.
- After an update, the page goes on with the new program within a minute. Browsers stay signed in.

The page then runs for a long time. In a browser that is not yours, sign out when you are done.

## From a phone or another computer

The page listens on this computer only. [Tailscale](https://tailscale.com) can pass it on to your other
devices in the same tailnet. Pocketop sets up no other way in.

```sh
pocketop web --tailscale on     # starts the page with your login, and lets your devices reach it
pocketop web --tailscale off    # stops passing it on. The page stays on for this computer
```

`on` does what [`--always on`](#keep-it-on) does, and asks Tailscale to pass the page on. It prints a
short address, such as `atlas:7678`: the name of the computer in Tailscale, and the port.

1. Turn Tailscale on, on the other device.
2. Type `atlas:7678` there. There is no DNS to set up, because a tailnet has MagicDNS on from the start.
   If the browser searches for it instead, type `http://atlas:7678`.

On a device that is signed in to Tailscale with the same account as this computer, that is all. For
[another device](#who-needs-a-link), run `pocketop web --tailscale on --link`, and scan the code or open
the link there.

Run `on` again after you update from an older Pocketop, or when this computer changes its Tailscale
account. It notes who you are.

On this computer itself, use `http://127.0.0.1:7678`. On Linux, `atlas:7678` leads there too.

The short address only forwards to the long one, such as `https://atlas.tail1234.ts.net:7679`. The page is
there, with HTTPS, and [never over plain HTTP](security.md#a-proxy-in-front).

- Tailscale has to be installed and connected on this computer, and MagicDNS has to be on in your
  tailnet.
- On Linux, it may ask for your password. Tailscale lets only an administrator set this up, unless you are
  its operator, so `sudo` runs `tailscale serve`.
- The first time, Tailscale may show an address where you allow HTTPS for your tailnet. With HTTPS, the
  names of your computers and of your tailnet appear in public logs of certificates.
- Tailscale takes two ports: 7678 for the short address and 7679 for the page. With another port for the
  page, that one and the next. [`tailscale_port`](configuration.md#web) in your config file sets the second
  one, such as 443 for an address without a number, `https://atlas.tail1234.ts.net`. If Tailscale already
  passes one of the two on to something else, pick another one.
- After you change a port, run `pocketop web --tailscale on` again. It takes the old ones back. A new port is
  a new address, so a browser that needs a link needs a new one.

The traffic stays in your tailnet. Everybody in the tailnet can load the page, but only your devices get
in without a link. Whoever uses a device that is signed in to Tailscale as you gets in and can change
things, also another user of a computer or phone account that you share. So do not use `--tailscale on`
if you share such an account. Do not use `tailscale funnel`: it puts the page into the internet.

The [Android app](android.md) needs none of this. It connects to your machines itself.

### Through an SSH tunnel

Without Tailscale, SSH can bring the page of a server to your computer. Run this on your computer:

```sh
ssh -t -L 9000:127.0.0.1:7678 me@server pocketop web --no-open
```

Then open `http://127.0.0.1:9000` in your browser. It works until you press Ctrl-C. `9000` is any free port of
your computer. It is not 7678 here, because your own `pocketop web` may use that.

- On a Linux server, no link is needed, because the tunnel ends in a program that runs there as you. On a Mac
  or on Windows, take the link that the command prints, and put your port into it instead of 7678.
- Every user of your computer who opens that address gets in as you while the tunnel is open. So do not do this
  on a computer that you share.
- If the page runs on the server already, with `--always on`, leave out the command:
  `ssh -N -L 9000:127.0.0.1:7678 me@server`.
- For more than a quick look, [add the server over SSH](#over-ssh) to the page of your own computer. That needs no
  tunnel, and shows it next to your other machines.

## Privacy and security

- The page listens on `127.0.0.1` only. Other devices reach it only after
  [`--tailscale on`](#from-a-phone-or-another-computer).
- [Your own devices need no link](#who-needs-a-link). Everybody else signs in with a link, which works
  once, and can then do everything that the page can. This computer keeps only hashes of links and logins.
  **Sign out** ends a login, and so does the time in [`sign_in_lasts`](configuration.md#web), if you set
  one.
- On a computer that you share, add `--no-open` when you get a link, and copy it yourself. Otherwise
  others can read it in the list of running programs.
- This computer keeps a key for each machine that it reaches through its agent, in a file that only you
  can read. SSH passwords are kept in memory only.
- Removing a machine in the page does not revoke it there.

[Security](security.md#the-page-in-the-browser) has all of it, and [where the files
are](security.md#what-is-kept-where).

## Remove a machine

Open it, click **Settings**, then **Remove this machine**. The page forgets the machine and its key, and
shows a command: `pocketop devices revoke` with the ID of this browser. Run it on that machine. Until
then, the machine still lets the key in. There is nothing to run for a machine that you only reach over
SSH, or that lets you in [without pairing](security.md#without-pairing).

This computer cannot be removed. **Hide from this page**, at the same place, leaves it out of the list, and
**Add a machine** brings it back.

## Other things it does not do

| To | Use |
|---|---|
| Get notifications, use widgets, lock with your fingerprint, or tag machines | The [Android app](android.md) |
| Force a process to end, send another signal or change a priority | The [terminal interface](tui.md) on that machine |
| Change the rights of a device | `pocketop devices` on that machine |

## When it does not work

### In the terminal

| It says | Do this |
|---|---|
| `port 7678 is used by another program` | Pick another one with `--port`, or `port` in [your config file](configuration.md#web). A new port is a new address, so sign in again |
| Port 7678 is used by a `pocketop web` that is not yours | Another user runs one there, or yours runs with another `POCKETOP_STATE`. Pick another port with `--port` or in your config file |
| The path of a `config.toml`, and what is wrong in it | Fix the file, and run the command again. Nothing was changed. `--always off` and `--tailscale off` work without that |
| `the page does not run as root` | Run `pocketop web` without `sudo` |
| `this program was built without the page` | Use a release, or [build](https://github.com/pixelactstudio/pocketop#build) the page first |
| `web.json is damaged` or `web-machines.json is damaged` | Delete that file. Then run `pocketop web` again, or add your machines again |
| With `--always on`: a `pocketop web` already runs on the port | Stop that one with Ctrl-C, and run the command again |
| With `--always on`: `cannot reach the systemd of your user` | Run it in a session of your own, not through `su` or `sudo` |
| With `--always on`: the page does not answer | Read the log that the message names |
| `this needs Tailscale` | [Install Tailscale](https://tailscale.com/download), sign in, and run the command again |
| `Tailscale is not connected`, or `tailscale status --json` did not work | Open Tailscale, or run `tailscale up` |
| `this computer has no name in your tailnet` | Turn on MagicDNS in the [DNS settings](https://login.tailscale.com/admin/dns) of the tailnet |
| `Tailscale already passes port … on to something else` | The page needs two ports, 7678 and 7679 unless you changed them. Pick another one with `--port`, or with `port` or `tailscale_port` in [your config file](configuration.md#web). `tailscale serve status` shows what has them |
| `tailscale_port` … is the port of the page | Give [`tailscale_port`](configuration.md#web) another number than the port of the page, or remove it |
| `Tailscale Funnel opens port … to the whole internet` | Run the command that the message names |
| `Tailscale needs an administrator for this` | Run the commands that it prints, or run yours again in a terminal, where `sudo` can ask for the password |
| `Tailscale does not pass port … on yet` | Allow HTTPS for your tailnet, at the address that Tailscale shows or in its DNS settings, and run the command again |

### In the browser

| The page says | Do this |
|---|---|
| Run `pocketop web --tailscale on` on the computer of this page | The short address reached it, but it has no HTTPS address for you. Run that command there |
| Open Pocketop with a link, or You are signed out | Run `pocketop web --link` and open the new link. A login ends after [`sign_in_lasts`](configuration.md#web), if you set it. It counts for one address: to a browser, `localhost` and `127.0.0.1` are two, and so are two ports. If you expected to get in [without a link](#who-needs-a-link), check there, and run `pocketop web --tailscale on` again |
| This link was already used or is too old | Run `pocketop web --link` again. If you did not use it, and the terminal says `Signed in: …`, somebody else did: [end all logins](security.md#end-all-logins) |
| Pocketop web does not answer | Run `pocketop web` on the computer again. The page comes back by itself |
| This browser may not … | [Allow it on that machine](#another-machine). The note shows the command |
| Only an administrator may change this | [Change it in the config file](#change-the-recording-in-the-config-file). The page shows the lines |
| A machine does not answer | Check that it is on, that `pocketop status` finds the agent there, and that this computer reaches it. A [firewall](install.md#paired-devices) may block TCP port 7677 |
| A machine does not know this browser any more | Somebody revoked it, or the agent was removed with its data. Add it again |
| A machine only lets paired devices in, or SSH did not work | See [Adding a machine](troubleshooting.md#adding-a-machine) |
| Something else answers for a machine | Its certificate is not the one from pairing. That is expected after a new installation of the agent: remove the machine and add it again. Otherwise, find out why first |
| Not the same version, or Update Pocketop | Update Pocketop as the page says |
| Too many pages are open | Close other tabs of Pocketop |
