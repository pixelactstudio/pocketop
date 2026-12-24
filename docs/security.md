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

Access is off until you turn it on. Then the agent listens on the one interface you chose, never on
all of them, and never on a public address.

1. `pocketop pair` shows a QR code with the fingerprint of the certificate and a code that works once
   and expires after five minutes.
2. The device makes a key of its own, which never leaves it, and signs a random number of the agent.
3. From then on, it proves this with every connection, before the agent sends anything.

A new device may only look. To let it do more takes an administrator, because otherwise any program
you run could give itself these rights. What a device changes, and what it tries without the right
to, is recorded in the history. [Device protocol](protocol.md) has all details.

There are three rights: to end processes, to restart services, and to change alerts. The first two
also need the helper. The third lets a device make this machine send messages to any address:
see [Alerts](alerts.md).

## The helper

The agent talks to the network, so it cannot end processes or restart services itself. A second, very
small service does that. It is only there after `pocketop install --helper`.

The helper only listens to the agent, and checks each request again. It refuses:

- Pocketop itself, and the first processes of the system
- systemd, D-Bus and user sessions, and their counterparts on Windows
- Services that are not in the list of services, or are stopped. One that failed can be restarted

On Linux it cannot reach the network, and starts only when it is asked.

## What leaves the machine

Nothing, until you add a receiver, a heartbeat or a paired device. Then only messages go to that
receiver, requests to that address, and live data to that device. Pocketop does not look for updates
and reports nothing to its authors.
