---
title: Android app
description: How to install the app, pair it with a machine, and decide what it may do
---

The app shows your machines live, with their history, processes, services and alerts. It connects to
each machine directly. There is no server in between, so the phone has to reach the machine: over
[Tailscale](https://tailscale.com), in the same local network, or in another private network. On a computer,
[`pocketop web`](web.md) shows your machines in the browser.

## Install the app

It needs Android 7 or newer on an ARM64 phone, which is nearly every phone.

1. Open the [download page](https://pocketop.damnlabs.com/download#phone) on a computer and scan the
   code with the camera of the phone. Or open the page on the phone and tap **Download the app**.
2. Open the downloaded file. Android asks once whether your browser may install apps. Allow it, and
   go back.

The app is not in the Play Store.

## Update

The app checks each time you open it whether there is a newer version. Then a line on the first
screen says so. A release looks for newer releases, and a nightly build for newer nightly builds. It
never updates by itself:

1. Tap the line, or open **Settings**, **Updates**.
2. Tap **Update to** with the new version. The first time, Android asks you to allow Pocketop to install
   apps. Allow it, and go back. Before Android 8, this is **Unknown sources** in the security settings.
   On Android 7.0, the page of the release opens instead, and you install the file yourself.
3. The button and the first screen show how far the download is. You can leave the app meanwhile. If
   notifications are allowed, one shows the progress and says when the update is ready.
4. Android asks whether to install the update. Confirm it. Your machines stay. The app closes while it
   is installed. Open it again after that: the first screen says that it was updated.

If an update does not work, the page says why, also after the app was closed, and you can try again.
After you cancelled, it does not download the same file again.

The app downloads the file from the [releases on GitHub](https://github.com/pixelactstudio/pocketop/releases)
and compares it with the checksum of the release. Android only installs it when it is signed with the
same key as the app on the phone. If you installed a test build, which has another key, remove it first,
install the release and pair your machines again.

The check asks `github.com` where its latest release is, and reads the version from the answer. A
nightly build reads it from the small file `VERSION` of the nightly release instead. The check sends
nothing about you, your phone or your machines. As with every request, GitHub sees the address of the
network that it comes from. To turn it off, open **Settings**, **Updates** and switch off **Check for
updates**. Then the app sends no request for this.

You can also install a new file over the old one yourself.

## Pair

1. On the machine, run `pocketop pair`.
2. It asks how the phone connects, if there is a choice. With **Tailscale** it works from anywhere, and the
   phone needs the Tailscale app, signed in to the same network. **Local network** only works at that place.
   **Both**, the first choice, uses whichever works where you are.
3. It asks what the phone may do. Without a choice, it may only look. Then it shows a QR code and a link.
4. In the app, tap **Add a machine**, then **Scan the QR code**. Without a camera, paste the link.
5. The app pairs with the machine and opens its page. After pasting, tap **Pair** first.

The code works once and expires after five minutes. For the next phone or machine, run
`pocketop pair` again. To move a phone to another network, pair it again and choose that one.

The machine tells the phone its addresses in the networks that the phone was paired for, so the phone
finds it after an address has changed.

If access is off in the [config file](configuration.md#remote), as it was at first up to version 0.2,
`pocketop pair` asks whether to turn it on.

## What you see

The first page lists your machines, with their use of the processor, memory and disks, and what is firing.
Tap one to open it:

| Tab | Shows |
|---|---|
| **Overview** | A live graph, with chips to choose what it shows. Below it are the measurements, the busiest programs, the health of the machine, the open ports and the logs. Each measurement has a page of its own: processor, memory, network, disks, graphics card, temperatures, battery and power |
| **History** | Graphs of up to a year, the busiest moments, events, and who used what. Touch a graph to see what ran at that moment |
| **Running** | Processes, services and containers. Each one has a page |
| **Alerts** | What is firing, the last 7 days, rules, receivers and quiet hours |

- **Temperatures** stand beside the numbers that they belong to, such as that of the processor. They turn amber
  within 10 degrees of the limit. Their page also has a graph for each fan, where the machine tells its
  speed.
- **Network** has a page for each interface, with its graph, history and addresses.
- **About this machine**, behind the three dots, has the hardware, the system and the version of Pocketop.

### Foldables and tablets

A large screen shows two pages next to each other: the graph on the left and the list on the right, or a list and
what you picked in it. On a foldable phone, they meet at the fold. Half folded, with the fold across, the graph
is above it. You can fold and unfold at any time: the page and what you picked stay. On a wide screen, the
tabs are at the left.

## Several machines at once

One code can hold several machines. Make it on a phone that has them, or in
[`pocketop web`](web.md#show-on-another-device). Scan it or paste the link as above, and tap **Add all**.

## Show on another device

**Settings**, **Show on another device** makes one link for your machines. For only one, open it, tap the
three dots, then **Show on another device**. Choose **Only look** or **The same as this phone**, and tap
**Make the link**. Another phone scans the QR code. For a computer, send or copy the link, and paste it under
**Add a machine** in `pocketop web`. It works once, for five minutes, and whoever has it gets in.

A machine takes part when it is connected, has a new enough Pocketop, and lets this phone let devices in,
see below. The app says why one does not.

## What the phone may do

A phone may look, and what you allow it. Run this on the machine, pick the phone, and switch its
rights on and off:

```sh
pocketop devices
```

| Permission | When pairing | Later |
|---|---|---|
| End processes | `--allow-kill` | `--kill` |
| Restart services | `--allow-services` | `--services` |
| Change alert rules, receivers and quiet hours | `--allow-alerts` | `--alerts` |
| Read the log of the system, which can hold passwords | `--allow-logs` | `--logs` |
| Change what is recorded and for how long, and so delete history. Turn on usage data and crash reports | `--allow-settings` | `--settings` |
| [Let other devices in](security.md#letting-other-devices-in), and remove them | `--allow-invite` | `--invite` |

With the options, nothing is asked, except whether to install the helper if it is missing. Only an administrator can permit more, so the commands start `sudo` on Linux
and macOS. On Windows, use a PowerShell that runs as administrator:

```sh
pocketop pair --allow-kill --allow-services  # a new phone
pocketop devices allow "Pixel 9" --kill      # gives a phone one more right
pocketop devices deny "Pixel 9" --kill       # takes it away
```

[Paired devices](install.md#paired-devices) has more about the commands, and
[Security](security.md#paired-devices) explains what protects the connection.

## Alerts on the phone

Turn on **Tell me on this phone** under **Settings**, **Notifications**. The app then asks your
machines for alerts every 15 minutes, also when it is closed, and shows new ones as notifications.
**Ignore for a day** in a notification silences that alert on this phone only. For a
service that systemd starts again and again under a new number, it covers each of its runs.

Such a notification comes late: up to 15 minutes, or hours while the phone lies still with its
screen off, and only when the phone can reach the machine. A machine that did not answer three times is
asked once an hour, until the phone joins another network or you open the app. For alerts that must
arrive at once, add a [receiver](alerts.md#receivers) such as ntfy or Telegram.

For a rule about one thing, open the disk, the program or the service in the app and tap **Alert me
about this**. The rule opens already filled in, and you only save it. When there is a rule for that
thing already, it opens that one. This needs the right to change alert rules.

The page of a disk also says how its drive is: whether it reports a failure, how worn it is, how long
it was in use, and its errors. `Not known` does not mean that it is well, see
[disk health](calculations.md#disk-health).

## Good to know

- **Machines with an alert** stand at the top of the list, until you put the machines in your own order.
- **Hold a machine** in the list and move it to put your machines in any order. Widgets follow that
  order. New machines go to the end.
- **Hold a machine** and let go to rename it, change its tags, connect again or remove it. Once you have
  your own order, **Sort by alerts and name** there brings the automatic one back.
- **Pin a graphics card** when a machine has several: open the graphics card from the overview, choose a card
  and tap the pin at the top. The overview then always shows that card, also while it is asleep. Tap the
  pin again and it shows the first card that is awake. A sign marks the card that is on the overview.
- **Hold a live graph** and it stops. Move the finger to read a value. It goes on when you let go.
- **How worn a battery is** stands on the page of the battery: how much of its original capacity it still
  holds, and its charge cycles when it counts them. The machine needs a new enough Pocketop.
- **Keep the screen on** in the settings holds the screen on while you watch live values.
- **What is new** opens once by itself after an update that has something to show, with moving pictures.
  Later it is in the settings, as a list.
- **Report a problem** in the settings opens a new issue on GitHub in your browser. The versions of the
  app, of Android and of Pocketop on your machines are filled in. Names of machines, addresses and
  programs are not. Anyone can read the issue.
- **Some things are not listed here.** Try holding, pulling and tapping.

## Widgets and lock

- **Widgets:** touch and hold the home screen, choose the widgets of Pocketop, and pick a machine.
  There is one for all machines, one machine, one graph, one number, the busiest programs, the
  services and containers that you pick, the disk space, the battery and the alerts. They show the
  values of the last reading with its time. Tap the two arrows in the corner to read again.
  **Widgets** in the settings changes how often all of them are read: every 15 or 30 minutes, every
  hour, every 3 hours, or only when you open the app. Less often saves battery. Values turn grey when
  two readings did not come, or when a machine was not reached.
- **Lock** in the settings asks for your fingerprint or the lock of your phone, and you choose how soon
  after you left the app. **Hide in recent apps** there takes away its picture in the list of recent apps.
  On Android 12 and older, that also forbids screenshots. [Security](security.md#the-android-app) says
  what the lock protects.

**Widgets** in the settings also says when the readings come later than chosen. The battery saver delays
them, and some phones hold back apps that are rarely used. On a Samsung, open the settings of the phone
for Pocketop, choose **Battery**, then **Unrestricted**. Also take Pocketop out of the sleeping apps
under **Settings**, **Battery**, **Background usage limits**.

## Usage data and crash reports

The app can send [usage data and crash reports](telemetry.md) to the makers of Pocketop. They are not
linked to your name or account. In the EU, the EEA, the United Kingdom, Switzerland and India, and
when the country is unknown, it sends nothing until you allow it. Elsewhere it is on, and the app says
so once.

**Usage data** in the settings has two switches for this phone, and lists what is collected and what
never is. It also turns your machines off, all at once or one by one. Turning one on needs the right
to change its settings. A machine that cannot be reached shows **Pending**, and hears of it when the
app is connected to it again.

## Remove the app

Remove it like any other app. That deletes its keys and settings. To also end the access of the phone,
revoke it on each machine, as below.

## Remove a phone or a machine

- **A phone that is lost or sold:** on another phone, open **Settings**, **Devices**, tap it, then
  **Remove**. It is removed from all machines that let this phone do it, and the app says where it stays.
  [`pocketop web`](web.md#devices) has the same. On one machine, run `pocketop devices`, pick it and choose
  **Remove it**. Then look for devices that you do not know: the lost phone may have let them in.
- **A machine in the app:** open it, tap the three dots, then **Remove**. The phone deletes its key.

## When it does not connect

When Tailscale is off on the phone and a machine waits for it, the line above the list says so. Tap it
to open the Tailscale app. The machines connect as soon as Tailscale is on.

Otherwise open the machine. The app shows which addresses it has tried and what came back, when it tries
again, and what to check. **Try now** does not wait for that.

| The app says | Do this |
|---|---|
| The machine does not answer | Check that the machine is on, that `pocketop status` finds the agent, and that the phone is in the same network or in Tailscale. A [firewall](install.md#paired-devices) may block TCP port 7677 |
| The code is wrong, was already used, or is older than five minutes | Run `pocketop pair` again |
| The machine refused this phone | Somebody revoked it, or the agent was removed with its data. Pair again |
| Its certificate is not the one from the pairing | Expected after a new installation of the agent: remove the machine in the app and pair again. Otherwise, something else answers at this address |
| Not the same version | Update the app and Pocketop on the machine |
