---
title: In the browser
description: How to open the page of `pocketop web`, what it shows, and what it may do
---

`pocketop web` shows your machines on a page in the browser, live, with their history, processes,
services and alerts. The page is part of the program, so there is nothing else to install. Only this
computer can reach it. There is no account and no server in between, and the page loads nothing from
the internet.

## Open it

```sh
pocketop web
```

It prints a link, opens it in your browser and runs until you press Ctrl-C. Run it as yourself, not
with `sudo`.

The link signs the browser in. It works once, for five minutes, and the browser stays signed in. For
another browser, or a new link, run `pocketop web` again. While one already runs, this only gives a
link for it.

| Command | Does |
|---|---|
| `pocketop web --no-open` | Only prints the link, and opens no browser |
| `pocketop web --control` | Gives a link that may also [change things](#what-the-page-may-do) |
| `pocketop web --port <port>` | Uses another port than 7678 |

No browser opens where there is no screen for it, such as over SSH. Copy the link then.

Without the agent, the page shows this computer live, but no history, no alerts and no network use per
process.

## What you see

### All machines

The first page lists this computer and your paired machines. Each has its processor use over the last
hour, day or week, its memory, fullest disk, network, temperature and uptime. Move the pointer over a
graph, or use the arrow keys, to read all machines at the same moment.

| At the top | Does |
|---|---|
| **Add a machine** | [Pairs another one](#add-a-machine) |
| The bell | Shows what is firing on all machines |
| **Find a machine**, or `/` | Filters the list, when there is more than one |
| The settings button | Opens the [settings of this browser](#settings-of-this-browser) |

With more than one machine, **Compare** shows them in a table that sorts by any column.

### One machine

| Tab | Shows |
|---|---|
| **Overview** | A live graph of the processor, memory, network, disks or graphics card, the other measurements and the busiest programs. Each measurement has a page of its own, with heat, power, battery and each disk |
| **History** | Graphs of up to a year, events, records, and who used what by app, user, service, container or address. Click a moment in a graph to see what ran then |
| **Running** | Processes, as programs, as families or one by one, services, containers, open ports and the log |
| **Alerts** | What is firing and why, past alerts, rules, and receivers with the quiet hours |
| **Settings** | [The settings of that machine](#settings-of-a-machine): its name and connection, what it records, and what it is |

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
| **General** | The name of a paired machine on this page, its connection with **Connect again**, what it sends as usage data, what this browser may do there and how to change that, and **Remove this machine**. It is there when the machine does not answer too |
| **Recording** | What the machine records, for how long it keeps it and how often it reads. Change it here, or see [the lines for its config file](#change-the-recording-in-the-config-file) |
| **About** | The hardware and the network, Pocketop on that machine, and what it cannot measure |

### Settings of this browser

The button at the top right opens them. All but the sign-in stays in this browser.

| Setting | Does |
|---|---|
| Theme | Follows the system, or is always dark or light |
| Temperature | Shows temperatures in °C or °F, everywhere but under **Alerts** |
| Price of 1 kWh | Shows on the page **Power** what the energy costs. You can also set it there |
| Sign out | Ends the login of this browser |

## Add a machine

The other machine needs Pocketop with its agent, and this computer has to reach it: in the same local
network, or over [Tailscale](https://tailscale.com).

1. In the page, click **Add a machine**. Under the command, choose what this browser may do there. The
   page puts the options into the command. To only look, choose nothing.
2. Run the command on the other machine: `pocketop pair`. It asks how this computer reaches it, if
   there is a choice. Then it shows a QR code and a link.
3. Copy the link, paste it under **Paste the link**, and click **Add the machine**.

The link works once, for five minutes. To that machine, this browser is a
[paired device](install.md#paired-devices), like a phone. `pocketop devices` there lists it with the name
of this computer, followed by `, browser`.

The page connects to a machine only while the page is open and in view.

## What the page may do

Two things limit it: the link that you signed in with, and the machine.

| Signed in with a link from | The page can |
|---|---|
| `pocketop web` | Look, read logs, and add, rename and remove machines |
| `pocketop web --control` | Also end processes, restart services, and change alert rules, receivers, quiet hours and what is recorded. It can send a test message to a receiver |

The right to change things ends 12 hours after the sign-in. All rights but looking also end when
`pocketop web` stops. The browser stays signed in, but can only look, without logs. Open a new link to
get the rights back.

### This computer

The page acts with your rights, never with more:

- It can end your own processes, not those of other users.
- Restarting a system service usually takes an administrator, so it fails. The page then shows the
  command for a terminal.
- Of what is recorded, it can only change the quiet hours, under **Alerts**. The rest takes an
  administrator, [in the config file](#change-the-recording-in-the-config-file).
- It reads the log as you, so on Linux you may see only a part of it.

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

That machine decides what the browser may do there. At first it may only look, until an administrator
there allows more. The page can use a right only when both the machine and the sign-in allow it. So
after you allow something there, you also need a link from `--control`. Reading the log does not need
it.

Run these on the other machine:

```sh
sudo pocketop install --helper   # once, for processes and services
pocketop devices                 # pick the browser, and switch its rights on or off
```

On Windows, leave out `sudo`, and use a PowerShell that runs as administrator for both.
[Paired devices](install.md#paired-devices) lists the rights.

### Never from the page

- Forcing a process to end. **End process** only asks it to close.
- Pairing devices with a machine, or changing their rights.
- Turning usage data and crash reports on or off.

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

It runs as you, never as root or as part of the agent. `on` also prints a link, as `pocketop web` does.
For a new link later, run `pocketop web` or `pocketop web --control`. To change the port, run
`--always on` again with `--port`.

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
- After an update, the page goes on with the new program within a minute. Browsers stay signed in, but
  need a new link to read logs, add machines or change things.

The page then runs for a long time, so sign out when you are done.

## From a phone or another computer

The page listens on this computer only. [Tailscale](https://tailscale.com) can pass it on to your other
devices in the same tailnet:

```sh
pocketop web --always on                          # or keep `pocketop web` running
tailscale serve --bg 7678                         # on Linux, with sudo
pocketop web --url https://atlas.example.ts.net   # a link for the other device
```

1. Use the address that `tailscale serve` prints in place of the example. `tailscale serve status` shows
   it again. On Linux, `tailscale serve` needs `sudo`, unless you are the operator of Tailscale. With
   another port than 7678, give that port.
2. Open the link on the other device. It works once, for five minutes, and whoever uses it first gets in.
3. To change things from there, add `--control` to the last command.

`tailscale serve --https=443 off` ends it.

The traffic stays in your tailnet. Everybody in the tailnet can load the page, but only a link signs in,
so give it to nobody else. Do not use `tailscale funnel`: it puts the page into the internet.

The [Android app](android.md) needs none of this. It connects to your machines itself.

## Privacy and security

- The page listens on `127.0.0.1` only.
- A browser signs in only with a link, which works once. This computer keeps only hashes of links and
  logins. **Sign out**, in the settings of this browser, ends a login.
- On a computer that you share, use `--no-open` and copy the link yourself. Otherwise others can read it
  in the list of running programs.
- This computer keeps a key for each paired machine, in a file that only you can read.
- Removing a machine in the page does not revoke it there.

[Security](security.md#the-page-in-the-browser) has all of it, and [where the files
are](security.md#what-is-kept-where).

## Remove a machine

Open it, click **Settings**, then **Remove this machine**. The page forgets the machine and its key, and
shows a command: `pocketop devices revoke` with the ID of this browser. Run it on that machine. Until
then, the machine still lets the key in.

## Other things it does not do

| To | Use |
|---|---|
| Get notifications, use widgets, lock with your fingerprint, or tag machines | The [Android app](android.md) |
| Force a process to end, send another signal or change a priority | The [terminal interface](tui.md) on that machine |
| Pair devices and change their rights | `pocketop pair` and `pocketop devices` on that machine |
| Turn usage data and crash reports on or off | `pocketop telemetry` on that machine, or the app |

## When it does not work

### In the terminal

| It says | Do this |
|---|---|
| `port 7678 is used by another program` | Pick another one with `--port`. A new port is a new address, so sign in again |
| Port 7678 is used by a `pocketop web` that is not yours | Another user runs one there, or yours runs with another `POCKETOP_STATE`. Pick another port with `--port` |
| `the page does not run as root` | Run `pocketop web` without `sudo` |
| `this program was built without the page` | Use a release, or [build](https://github.com/pixelactstudio/pocketop#build) the page first |
| `web.json is damaged` or `web-machines.json is damaged` | Delete that file. Then run `pocketop web` again, or add your machines again |
| With `--always on`: a `pocketop web` already runs on the port | Stop that one with Ctrl-C, and run the command again |
| With `--always on`: `cannot reach the systemd of your user` | Run it in a session of your own, not through `su` or `sudo` |
| With `--always on`: the page does not answer | Read the log that the message names |

### In the browser

| The page says | Do this |
|---|---|
| Open Pocketop with a link | Run `pocketop web` and open the new link. A login counts for one address: to a browser, `localhost` and `127.0.0.1` are two, and so are two ports |
| This link was already used or is too old | Run `pocketop web` again. If you did not use it, and the terminal says `Signed in: …`, somebody else did: [end all logins](security.md#end-all-logins) |
| Pocketop web does not answer | Run `pocketop web` on the computer again. The page comes back by itself |
| This browser may not … | Do what the note says: open a new link, often from `--control`, or allow it on the machine |
| Only an administrator may change this | [Change it in the config file](#change-the-recording-in-the-config-file). The page shows the lines |
| A machine does not answer | Check that it is on, that `pocketop status` finds the agent there, and that this computer reaches it. A [firewall](install.md#paired-devices) may block TCP port 7677 |
| A machine does not know this browser any more | Somebody revoked it, or the agent was removed with its data. Add it again |
| Something else answers for a machine | Its certificate is not the one from pairing. That is expected after a new installation of the agent: remove the machine and add it again. Otherwise, find out why first |
| Not the same version, or Update Pocketop | Update Pocketop as the page says |
| Too many pages are open | Close other tabs of Pocketop |
