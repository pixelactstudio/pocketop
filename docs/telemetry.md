---
title: Usage data and crash reports
description: What is sent to the makers of Pocketop, why, and how to turn it off
---

Pocketop can tell its makers which systems and features are used, and what goes wrong. That shows us what to
fix and improve first. It is not linked to your name or account, and has little to no effect on you.

[pocketop.damnlabs.com/privacy](https://pocketop.damnlabs.com/privacy) lists everything that is collected, and
so does `pocketop telemetry`. Both come from
[one list](https://github.com/pixelactstudio/pocketop/blob/main/packages/telemetry/collected.json), and a test
fails when the service sends a field that is not in it.

## See it

```sh
pocketop telemetry         # whether it is on, and what is collected
pocketop telemetry show    # exactly what gets sent, as JSON
```

## Turn it off or on

There are two switches: **usage data** and **crash reports**.

| Where | How |
|---|---|
| The machine | `pocketop telemetry off`, or **Usage data and crash reports** in the commands of the interface, with `:` |
| The machine, for good | `usage = false` and `crashes = false` under [`[telemetry]`](configuration.md#telemetry) in the config file |
| From a paired phone | **Usage data** in the settings of the app, for one machine or for all of them |
| The app itself | The same page. The app has its own switches |
| From the [page in the browser](web.md) | **Usage data** in the settings of the machine |
| The website | [The privacy page](https://pocketop.damnlabs.com/privacy) |

Every paired phone may turn a machine off. To turn it on, it needs the right `--settings`. A machine that the
phone cannot reach is **pending**, and is turned off as soon as the phone reaches it. The page in the browser
needs that right for both, and otherwise only shows whether it is on.

Off means that nothing is sent, except for a message that is already on its way. The random number that told
the machine apart is thrown away, with everything that was counted. While the config file has a mistake, nothing
is sent either, because the mistake can be in the line that forbids it.

## When something is sent

- **In the EU, the EEA, the UK, Switzerland and India**, and when the country is unknown, nothing is sent
  before somebody has agreed. The interface asks once. Closing the question without an answer is no
  consent, so nothing is sent then either.
- **Elsewhere** it is on by default, and the interface says so. Nothing is sent in the first hour, so there is
  time to turn it off.

The agent learns the country from our server, which sees it from the connection. So until somebody has
decided, it asks that server after each start and before it sends something. This request says nothing about
the machine. After a decision, it is not made any more.

The agent sends its usage data once a day, as one message. A crash report goes out at its next start, because
after a crash there is no time for it, and there are at most five a day. When the service was stopped by
force while the machine kept running, it says so at its next start. A power cut or a reset of the machine is not
sent.

The Android app asks our server for the country once a day. It sends what is used within about half a minute
while it is open, and a crash at the latest at its next start.

## Where it goes

To `pocketop.damnlabs.com/ingest`, our own address. From an agent, it drops everything that is not in the
list, and adds the country. The app and the website do that themselves, before they send anything. Then it passes the rest on to [PostHog](https://posthog.com) in the United States, which keeps it for
us. Your IP address is not passed on.

Error messages can hold anything. So before a crash report leaves the machine, file paths, addresses, the
name of the machine and everything in quotation marks are taken out.

On a machine, only the agent sends something, and the interface tells it what is used. Without an agent,
nothing is collected there.

## Whom to ask

Pixelact Studio is responsible: [hello@pixelactstudio.com](mailto:hello@pixelactstudio.com). To see or delete
what we have, send us the random number: the `distinct_id` that `pocketop telemetry show` prints, or the one that
the app shows under **Usage data**, and the website under [Privacy](https://pocketop.damnlabs.com/privacy). We cannot find it by your name.
