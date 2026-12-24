---
title: Android app
description: How to install the app, pair it with a machine, and decide what it may do
---

The app shows your machines live, with their history, processes, services and alerts. It connects to
each machine directly. There is no server in between, so the phone has to reach the machine: over
[Tailscale](https://tailscale.com), or in the same local network.

## Install the app

It needs Android 7 or newer on an ARM64 phone, which is nearly every phone.

1. Open the [download page](https://pocketop.damnlabs.com/download#phone) on a computer and scan the
   code with the camera of the phone. Or open the page on the phone and tap **Download the app**.
2. Open the downloaded file. Android asks once whether your browser may install apps. Allow it, and
   go back.

The app is not in the Play Store and does not update itself. To upgrade, install the new file over the
old one. Your machines stay.

## Allow access on the machine

Access from other devices is off until you turn it on. As administrator,
put this into the [config file](configuration.md#remote) of the machine. `pocketop config path`
prints where it is:

```toml
[remote]
enabled = true
interface = "tailscale" # or "lan"
```

The agent notices the change by itself. With `tailscale`, the phone needs the Tailscale app, signed in
to the same network.

## Pair

1. On the machine, run `pocketop pair`. It shows a QR code and a link.
2. In the app, tap **Add a machine**, then **Scan the QR code**. Without a camera, paste the link.
3. The app shows the name and the address of the machine. Tap **Pair**.

The code works once and expires after five minutes. For the next phone or machine, run
`pocketop pair` again.

## What the phone may do

A new phone may only look. An administrator of the machine can permit more:

| Permission | When pairing | Later |
|---|---|---|
| End processes | `--allow-kill` | `--kill` |
| Restart services | `--allow-services` | `--services` |
| Change alert rules and receivers | `--allow-alerts` | `--alerts` |

```sh
sudo pocketop install --helper                      # once, for processes and services
sudo pocketop pair --allow-kill --allow-services    # a new phone
sudo pocketop devices allow <id> --kill --services  # a phone that is already paired
```

`devices allow` sets all permissions at once, so name those that it should keep.
[Paired devices](install.md#paired-devices) has the commands for Windows, and
[Security](security.md#paired-devices) explains what protects the connection.

## Alerts on the phone

The app is connected only while it is open, and it sends no notifications. To hear about alerts at any
time, add a [receiver](alerts.md#receivers) such as ntfy or Telegram.

## Remove a phone or a machine

- **A phone that is lost or sold:** `pocketop devices list` shows its ID, and
  `pocketop devices revoke <id>` ends its access.
- **A machine in the app:** open it, tap the pencil, then remove it. The phone deletes its key.

## When it does not connect

| The app says | Do this |
|---|---|
| The machine does not answer | Check that the machine is on, that `pocketop status` finds the agent, and that the phone is in the same network or in Tailscale. A [firewall](install.md#paired-devices) may block TCP port 7677 |
| The code is wrong, was already used, or is older than five minutes | Run `pocketop pair` again |
| The machine does not know this phone any more | Somebody revoked it, or the agent was removed with its data. Pair again |
| Its certificate is not the one from the pairing | Expected after a new installation of the agent: remove the machine in the app and pair again. Otherwise, something else answers at this address |
| Not the same version | Update the app and Pocketop on the machine |
