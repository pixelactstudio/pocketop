---
title: Network and ports
description: Who connects to whom, over which port, and what to open in a firewall
---

Pocketop needs no network. After the installation, no port is open to other devices, and no server of ours
is between your machines. This page shows everything that can go over a network, and what turns it on.

## All connections

```mermaid
flowchart TB
  subgraph machine [Your machine]
    tui[pocketop<br/>terminal interface] <-->|local socket| agent[Agent]
    web[pocketop web] <-->|pocketop api| agent
    browser[Your browser] <-->|127.0.0.1:7678| web
  end
  phone[Android app] <-->|TLS, port 7677| agent
  other[pocketop web on<br/>another computer] <-->|TLS, port 7677| agent
  other -.->|or SSH| api[pocketop api<br/>on your machine]
  devices[Browsers of your<br/>other devices] <-->|HTTPS, Tailscale| web
  agent -->|alerts| receivers[ntfy, email<br/>and others]
  agent -->|once a day| makers[GitHub: newer version?<br/>pocketop.damnlabs.com: usage data]
```

Lines that end in two arrows carry data in both directions, after somebody has connected.

## Ports that Pocketop listens on

| Port | Who listens | Where | When |
|---|---|---|---|
| TCP 7677 | The agent | Only in the networks that you chose, such as Tailscale or your local network | After you [pair a device](install.md#paired-devices), or name somebody in [`[people]`](configuration.md#people) |
| TCP 7678 | `pocketop web` | `127.0.0.1` | While it runs |
| TCP 7678 and 7679 | Tailscale, not Pocketop | The Tailscale address of the computer | After [`pocketop web --tailscale on`](web.md#from-a-phone-or-another-computer) |
| A changing one | `pocketop web` | `127.0.0.1` | While SSH asks for a password, to [pass the question on](security.md#over-ssh) |

- The agent never listens on all interfaces, and never on a public address.
- The interface, the faces and the scripts use no port. They reach the agent over a socket or named pipe that
  only you and administrators can open.
- `pocketop status` shows under `remote access` where the agent listens now.
- To change them: [`port` and `interface` under `[remote]`](configuration.md#remote), and [`port` and
  `tailscale_port` under `[web]`](configuration.md#web).

## Connections that Pocketop opens

| To | Who | When | Turn it off |
|---|---|---|---|
| `github.com` | Agent, app | For the number of the newest version: the agent once a day, the app each time you open it | [`check = false`](configuration.md#updates), and **Settings**, **Updates** in the app |
| `github.com` | `pocketop update`, `pocketop face install`, the install script | When you run them | |
| `pocketop.damnlabs.com` | Agent, app | For [usage data and crash reports](telemetry.md) | `pocketop telemetry off`, and the switches of the app |
| Your [receivers](alerts.md#receivers) | Agent | When an alert fires or ends | Remove them |
| The address of your [heartbeat](alerts.md#heartbeat) | Agent | Every 5 minutes | Remove it |
| Your other machines, port 7677 | `pocketop web`, app | While the page or the app is open. The app also for its notifications and widgets | Remove the machine |
| Your other machines, SSH | `pocketop web`, through your `ssh` | While the page is open | Remove the machine |
| The DNS resolver of the machine | Agent, interface | When somebody looks at a list of remote addresses | |

[What leaves the machine](security.md#what-leaves-the-machine) says what is in each of them.

## Which way fits

| You want to see | From | Use | Opens a port |
|---|---|---|---|
| This computer | This computer | `pocketop`, or [`pocketop web`](web.md) | no |
| A machine, from anywhere | A phone | [Pair](android.md#pair) over Tailscale | 7677, in Tailscale only |
| A machine, at home | A phone | [Pair](android.md#pair) in the local network | 7677, in that network only |
| Your machines | A browser on your computer | [Add them](web.md#add-a-machine) over Tailscale or with a link | 7677 on those machines |
| A server that you reach only over SSH | A browser on your computer | [Over SSH](web.md#over-ssh) | no |
| Your machines | A browser on a phone or tablet | [`--tailscale on`](web.md#from-a-phone-or-another-computer) | 7678 and 7679, in Tailscale only |
| A server | A terminal on your computer | `ssh -t me@server pocketop` | no |

### Tailscale

[Tailscale](https://tailscale.com) connects your devices as if they were in one network, wherever they are,
and nobody else gets into it. It is the way that needs the least: nothing to open in your router, and no
address that changes. Pocketop does not contain it and does not need an account there. It only uses it when
it is installed.

It does three separate things for Pocketop:

1. A way to port 7677, for [paired devices](install.md#paired-devices).
2. Proof of whose a device is, so that your own ones get in [without
   pairing](security.md#without-pairing).
3. A way to the page, with HTTPS, after [`pocketop web --tailscale on`](web.md#from-a-phone-or-another-computer).

For the first two, a Headscale server of your own works as well, because it uses the same `tailscale` program.

### Another private network

WireGuard and others work by the name of their interface: `pocketop pair --network wg0`.

### Not over the open internet

There is no way to put port 7677 or the page on a public address, on purpose. Do not forward these ports in
your router, and do not use `tailscale funnel`.

## Firewall

Only a machine that phones or other computers connect to needs a rule: TCP port 7677, incoming, in the network
that you chose. [Paired devices](install.md#paired-devices) has the commands for Ubuntu, Fedora and Windows.
For all other ways, there is nothing to open. SSH uses the port of your SSH server, mostly 22.

## How a phone gets in

```mermaid
sequenceDiagram
  participant Y as You, at the machine
  participant A as Agent
  participant P as Phone
  Y->>A: pocketop pair
  Note over A: opens port 7677 in the<br/>networks that you chose
  A->>Y: QR code: addresses, fingerprint, code
  P->>Y: scans it
  P->>A: TLS. Only the certificate with that fingerprint
  A->>P: a random challenge
  P->>A: its new public key, the code, a signature
  A->>P: you are in, with these rights
  Note over A,P: from now on only the key, no code
```

The code works once and for five minutes. The key never leaves the phone. [Device protocol](protocol.md) has
every byte of it.

## How the page gets its data

```mermaid
flowchart TB
  subgraph this [This computer]
    browser[Browser] <-->|WebSocket on<br/>127.0.0.1| web[pocketop web]
    web <-->|starts it| own[pocketop api]
    own <--> agent1[Agent]
  end
  web <-->|TLS, with a key<br/>for each machine| agent2[Agent of<br/>a paired machine]
  web <-->|ssh| api[pocketop api<br/>on a server]
  api <--> agent3[Agent there]
```

The browser only ever talks to `pocketop web`. That one passes the messages on and keeps the keys, so no key
of a machine is in the browser. While no page is in view, it connects to no other machine.

## How much data it is

An idle agent sends nothing but what is in the table above. While somebody watches, only what has changed is
sent, about once a second, and only for the page on the screen. When the agent notices that nobody watches, it
goes back to its [slow readings](how-it-works.md#idle-and-live).
