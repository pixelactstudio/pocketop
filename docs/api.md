---
title: Data and requests
description: Everything that pocketop api takes and gives, with an example of each
---

`pocketop api` is the way to all data and actions of Pocketop, for [frontends](frontends.md), scripts
and programs of any kind. This page has every request, every message and every type. To learn how to
make a frontend with them, start with [Build a frontend](build-a-frontend.md).

There is no web address and no port. You start `pocketop api` as a program, write to its input and
read from its output, one JSON text per line:

```sh
echo '{"id":1,"request":{"type":"status"}}' | pocketop api
```

## At a glance

| Request | Gives you | Needs the agent |
|---|---|---|
| [`watch`](#watch) | Live numbers about every second: processor, memory, disks, network, sensors, battery, graphics cards, processes, services, containers, ports | no |
| [`status`](#status) | The agent and the machine: version, name, system, what is missing | yes |
| [`history`](#history) | One or more metrics over any time of the last year | yes |
| [`processesAt`](#processesat) | What ran at one moment in the past | yes |
| [`usage`](#usage) | Who used what in a time: by app, user, service, container or remote address | yes |
| [`events`](#events) | What happened: services, containers, ports, alerts, devices | yes |
| [`processDetails`](#processdetails) | Path, folder, files, ports and connections of one process | no |
| [`logs`](#logs) | The journal or the event log | no |
| [`kill`, `forceKill`](#kill-and-forcekill) | Ends a process | no |
| [`restartService`](#restartservice) | Restarts a service | no |
| [`alerts`](#alerts) | What is firing now | yes |
| [`alertRules`, `setRule`, `switchRule`, `removeRule`](#rules) | Lists and changes the alert rules | yes |
| [`receivers`, `setReceiver`, `removeReceiver`, `testReceiver`](#receivers) | Lists and changes where alerts go | yes |
| [`pair`, `devices`, `setPermissions`, `revoke`](#paired-devices) | Phones that may connect | yes |

| Message | Tells you |
|---|---|
| [`reply`](#reply) | The answer to a request |
| [`update`](#watch) | Live numbers that changed |
| [`alerts`](#alerts-by-themselves) | All alerts that are firing, whenever that changes |
| [`source`](#source) | Whether there is an agent |

## The rules

You send a `Call`: an `id` and a `request`. You get a `Message`.

- **The `id`** is a whole number from 0 to 4294967295 that you choose, such as 1, 2, 3 and so on. The
  reply has the same one. Replies can come in another order than the requests.
- **Every request gets exactly one reply**, also when something goes wrong.
- **Other messages come in between**, at any time. Look at `type` first.
- **It ends when its input ends**, after the last reply and the first numbers of a `watch`. So one line
  in a shell is enough to get an answer, and a frontend that ends takes it along.
- **Settings that are `null` in the types** can be left out of a request, and so can everything in `needs` and
  `permissions`, which then counts as `false`. All else has to be there, also an empty list such as
  `"except": []`.
- **Text is UTF-8.** A line can be long: all processes of a machine are easily several hundred KB.

### Units

| What | Unit |
|---|---|
| Times | Unix milliseconds. Only `started` of a process is in Unix seconds |
| Sizes | Bytes. For people, divide by 1024 |
| Rates, such as `downRate` | Bytes per second |
| Percent of the machine, a disk or a card | 0 to 100 |
| `cpu` of a process, service or container | Percent of one core, so three busy cores are 300 |
| `cpuMs` | Milliseconds of processor time. One busy core uses 1000 per second |
| Temperature | Degrees Celsius |

What each number means exactly, and why it can differ from other tools, is in
[Calculations](calculations.md).

### Reply

The `type` of a reply says what is in its `value`. Most have the name of the request. These four are
special:

| Reply | Means |
|---|---|
| `done` | It worked, and there is nothing to tell. For `watch` and everything that changes something |
| `pairing` | The answer to `pair` |
| `failed` | It did not work. `value` is a sentence for the user, so show it |
| `denied` | This needs an administrator. Only requests about paired devices get it |

A line that is no request is answered too, with its `id`, or with 0 if it has none. Unknown requests
name all that exist:

```json
{ "id": 9, "request": { "type": "processDetails", "pid": 4194303 } }
{ "type": "reply", "id": 9, "reply": { "type": "failed", "value": "There is no such process." } }
```

### Source

Says where the numbers come from. It arrives soon after the start, and again whenever the agent comes
or goes:

```json
{ "type": "source", "agent": true, "problem": null }
{ "type": "source", "agent": false, "problem": null }
```

`agent` is `false` when there is none. Then `pocketop api` reads the machine itself, with your rights:

- `watch`, `processDetails`, `logs`, `kill`, `forceKill` and `restartService` work as always.
- All other requests fail and say how to install the agent. Do not count on them, and ask again when
  a `source` with `"agent": true` arrives.
- `downRate` and `upRate` of processes are `null`, because only the agent can measure them.
- Alerts from before no longer count.

The live numbers go on when the agent comes or goes, so you do not have to send `watch` again.

`problem` is a sentence for the user when the agent is there but does not work.

## Live numbers

### watch

Starts the live numbers. Name what is on the screen now, and nothing else:

```json
{ "id": 1, "request": { "type": "watch", "needs": { "cpu": true, "memory": true } } }
{ "type": "reply", "id": 1, "reply": { "type": "done" } }
```

| In `needs` | Type | Good to know |
|---|---|---|
| `cpu` | [`Cpu`](#all-types) | Model, use of the machine and of each core, load |
| `memory` | `Memory` | Memory and swap |
| `disks` | List of `Disk` | Size, use, and what is read and written |
| `networks` | List of `Network` | Add up only those with `physical`, or VPNs and containers count twice |
| `temperatures` | List of `Temperature` | Every sensor. `critical` when the hardware names a limit |
| `batteries` | List of `Battery` | Charge, state, watts and seconds left |
| `gpus` | List of `Gpu` | A card that is `asleep` has no values |
| `processes` | `ProcessChanges` | The expensive one. Only changes arrive, see below |
| `services` | List of `Service` | systemd units or Windows services |
| `containers` | List of `Container` | Docker or Podman |
| `ports` | List of `Port` | What listens on a port, and for whom |

What is missing in `needs` counts as `false`. A new `watch` replaces the one before, and one with nothing
in it stops the numbers.

Then `update` messages arrive, about one per second:

```json
{ "type": "update", "update": {
  "time": 1767225600000, "uptimeSecs": 515008,
  "cpu": { "model": "AMD Ryzen 7 7700X", "usage": 12.5, "cores": [30.5, 8, 4.25, 7.25], "load": [1.52, 1.38, 1.2] },
  "memory": { "total": 33554432000, "used": 12884901888, "swapTotal": 8589934592, "swapUsed": 0 },
  "disks": null, "networks": null, "temperatures": null, "batteries": null, "gpus": null,
  "processes": null, "services": null, "containers": null, "ports": null
} }
```

**The first one** has everything that you asked for. An empty list or `null` in it means that the machine
has none, such as no battery.

**After that,** a part is `null` when it did not change. Keep what you have. A part that did change is
complete and replaces the old one.

**Processes** are the exception, because there are many. `changed` has the new ones and those with other
numbers, and `gone` has the PIDs that no longer exist. Keep them in a map by `pid`:

```json
{ "type": "update", "update": {
  "time": 1767225601000, "uptimeSecs": 515009,
  "cpu": null, "memory": null, "disks": null, "networks": null, "temperatures": null, "batteries": null, "gpus": null,
  "processes": {
    "changed": [{
      "pid": 4242, "parent": 1, "name": "postgres", "command": "postgres -D /var/lib/postgres/data",
      "user": "postgres", "service": "postgresql.service", "container": null,
      "cpu": 3.5, "memory": 268435456, "readRate": 0, "writeRate": 40960,
      "downRate": 1200, "upRate": 5400, "started": 1766710593
    }],
    "gone": [4711]
  },
  "services": null, "containers": null, "ports": null
} }
```

After each new `watch`, everything starts from nothing, so empty the map.

Three more things:

- **A slow reader gets fewer updates,** not old ones. Changes add up until you have read the last line.
- **Without the agent,** the first update has no real rates yet, because a rate needs two readings. Rates are
  zero in it, and the processor has its average since the machine started. The next one follows quickly. So for a
  graph, skip the first update after a `source` with `"agent": false`.
- **Containers:** the agent mostly may not ask Docker, so names come from your own rights. A process
  then has the short ID in `container`. Look it up as `id` in `containers`.

### Alerts by themselves

`alerts` arrives once at the start and whenever something changes. It is always the complete list, so
an empty one means that all is well:

```json
{ "type": "alerts", "alerts": [{
  "rule": "disk almost full", "subject": "/home", "severity": "warning",
  "message": "/home is 93% full, 7.9 GB free", "since": 1767222000000
}] }
```

## The past

These need the agent. It keeps every sample for 2 days, minutes for 14 days and quarter hours for a
year, unless [the config](configuration.md#history) says something else.

### history

Values of one or more metrics over a time, ready for a graph:

```json
{ "id": 2, "request": { "type": "history", "query": {
  "range": { "from": 1767139200000, "to": 1767225600000 },
  "points": 120,
  "metrics": ["cpu.used_percent", "disk.used_percent"]
} } }
{ "type": "reply", "id": 2, "reply": { "type": "history", "value": [
  { "metric": "cpu.used_percent", "label": "", "points": [
    { "time": 1767139200000, "average": 8.5, "peak": 41 },
    { "time": 1767139926051, "average": 9.25, "peak": 38.5 }
  ] },
  { "metric": "disk.used_percent", "label": "/", "points": [{ "time": 1767139200000, "average": 61.5, "peak": 61.5 }] },
  { "metric": "disk.used_percent", "label": "/home", "points": [{ "time": 1767139200000, "average": 74, "peak": 74 }] }
] } }
```

| Field | |
|---|---|
| `points` | The most you want per series, up to 2000. The width of your graph is a good choice |
| `metrics` | One or more of the names below |

- A metric with several things to measure has one series for each, with its name in `label`.
- `average` is the line to draw, and `peak` the highest value in that step. Show both: a short peak
  disappears in the average of a day.
- **Times without data are left out.** Draw a gap there, not a line, when two points are further apart
  than usual. The machine was off or asleep.
- The finest data that is still there is chosen for you. One sample is an average of 10 seconds, and `peak`
  the highest sample. With more `points` than samples, values repeat.
- Points start at multiples of `(to - from) / (points - 1)` milliseconds, rounded up. So a graph that moves on
  does not flicker, and there can be one point more than you asked for.

| Metric | Unit | `label` |
|---|---|---|
| `cpu.used_percent` | 0 to 100 | |
| `cpu.core_used_percent` | 0 to 100 | Number of the core, from `0` |
| `cpu.load` | Average of 1 minute. Not on Windows | |
| `memory.used_percent`, `memory.used_bytes` | 0 to 100, bytes | |
| `swap.used_percent` | 0 to 100 | |
| `disk.used_percent`, `disk.free_bytes` | 0 to 100, bytes | Where it is mounted |
| `disk.read_rate`, `disk.write_rate` | Bytes per second | Where it is mounted |
| `network.down_rate`, `network.up_rate` | Bytes per second | Interface, only physical ones |
| `temperature.celsius` | °C | Sensor |
| `gpu.used_percent`, `gpu.memory_used_percent` | 0 to 100 | Name of the card |
| `gpu.celsius`, `gpu.watts` | °C, watts | Name of the card |
| `battery.percent`, `battery.watts` | 0 to 100, watts | Number of the battery |
| `battery.discharging` | 1 while it runs down, otherwise 0 | Number of the battery |

### processesAt

What ran at one moment, and what it used in the interval around it. With this, a click on a peak in a
graph can show what caused it:

```json
{ "id": 3, "request": { "type": "processesAt", "time": 1767182400000 } }
{ "type": "reply", "id": 3, "reply": { "type": "processesAt", "value": {
  "range": { "from": 1767182385000, "to": 1767182415000 },
  "exact": true,
  "processes": [{
    "pid": 9120, "started": 1767182100, "parent": 9001, "name": "rustc", "command": "rustc --crate-name app",
    "user": "anna", "service": null, "container": null,
    "cpuMs": 28400, "memory": 734003200, "readBytes": 1048576, "writtenBytes": 52428800, "downBytes": 0, "upBytes": 0
  }]
} } }
```

These are amounts, not rates. For percent of one core, divide `cpuMs` by the length of `range` in
milliseconds, times 100. Here that is 28400 / 30000, or 95%.

For moments that are weeks ago, only totals by app are left. `exact` is then `false`, one entry stands for
all processes of an app, and its `pid` means nothing.

### usage

What was used in a time, added up:

```json
{ "id": 4, "request": { "type": "usage", "range": { "from": 1767139200000, "to": 1767225600000 }, "by": "app" } }
{ "type": "reply", "id": 4, "reply": { "type": "usage", "value": [{
  "name": "firefox", "cpuMs": 5400000, "memoryAverage": 2147483648, "memoryPeak": 3221225472,
  "readBytes": 104857600, "writtenBytes": 524288000, "downBytes": 1610612736, "upBytes": 73400320
}] } }
```

| `by` | One entry for each |
|---|---|
| `app` | Program, such as `firefox` |
| `user` | Account |
| `service` | systemd unit or Windows service |
| `container` | Container |
| `remote` | Address that programs talked to. Only `downBytes` and `upBytes` count |

`app` limits it to one program. With `by` set to `remote`, that answers "whom did this program talk to?":

```json
{ "id": 5, "request": { "type": "usage", "range": { "from": 1767139200000, "to": 1767225600000 }, "by": "remote", "app": "firefox" } }
```

The order is not promised, so sort by what you show. An entry called `other` has what was too small to
be listed, or belongs to no service or container.

### events

What happened, newest first:

```json
{ "id": 6, "request": { "type": "events", "range": { "from": 1767139200000, "to": 1767225600000 }, "kinds": ["service", "alertFiring"], "limit": 50 } }
{ "type": "reply", "id": 6, "reply": { "type": "events", "value": [{
  "time": 1767201000000, "kind": "service", "severity": "warning",
  "subject": "nginx.service", "message": "nginx.service has failed"
}] } }
```

| Field | |
|---|---|
| `kinds` | `agent`, `service`, `container`, `port`, `alertFiring`, `alertResolved`, `device` and `action`. Empty means all |
| `limit` | At most this many, up to 1000. For more, ask again with `to` set to the oldest `time` you have |

### status

The agent itself, and the machine it runs on:

```json
{ "id": 7, "request": { "type": "status" } }
{ "type": "reply", "id": 7, "reply": { "type": "status", "value": {
  "version": "0.2.0", "hostName": "workstation", "system": "Arch Linux",
  "started": 1766710600000, "cpu": 0.2, "memory": 17825792, "databaseBytes": 88080384,
  "oldest": 1735689600000, "clients": 1, "address": null,
  "problems": ["Network use per process needs more rights."]
} } }
```

`oldest` is where a view of the past can begin. `problems` lists what is missing and why, so show it
somewhere. `address` is where paired devices connect, if that is on.

## Look closer

These work without the agent, and show what you may see with your own rights. For more, start
`sudo pocketop`.

### processDetails

Everything about one process that would be too much for the list:

```json
{ "id": 10, "request": { "type": "processDetails", "pid": 4242 } }
{ "type": "reply", "id": 10, "reply": { "type": "processDetails", "value": {
  "program": "/usr/bin/postgres", "directory": "/var/lib/postgres/data",
  "command": "postgres -D /var/lib/postgres/data", "threads": 1,
  "parents": [[1, "systemd"]],
  "files": ["/var/lib/postgres/data/postmaster.pid"],
  "ports": [{ "protocol": "tcp", "address": "127.0.0.1", "port": 5432, "pid": 4242, "process": "postgres" }],
  "connections": [{ "protocol": "tcp", "local": "127.0.0.1:5432", "remote": "127.0.0.1:51514", "state": "ESTABLISHED" }]
} } }
```

What you may not see is `null`. `parents` goes from the direct parent up to the first process.

### logs

The journal on Linux and the event log on Windows, oldest first:

```json
{ "id": 11, "request": { "type": "logs", "query": { "service": "nginx.service", "limit": 100 } } }
{ "type": "reply", "id": 11, "reply": { "type": "logs", "value": [{
  "time": 1767225590000, "severity": "info", "source": "nginx", "message": "signal process started"
}] } }
```

| Field | |
|---|---|
| `limit` | At most this many of the newest lines, up to 10,000 |
| `service` | Only this service. Leave it out for everything |
| `after`, `before` | Only lines after or before this time |

A service that does not exist has no lines, and that is no mistake.

To follow the log, ask again every second or two with `after` set to the `time` of the last line. To
scroll back, ask with `before` set to the `time` of the first one.

## Actions

They use your own rights, never those of the agent. **Nobody asks again, so ask in your frontend.** When
you may not do it, the reply is `failed` with a sentence that says what would help.

### kill and forceKill

```json
{ "id": 12, "request": { "type": "kill", "pid": 4242, "started": 1766710593 } }
{ "type": "reply", "id": 12, "reply": { "type": "done" } }
```

`kill` asks a process to end, so it can still save its work. `forceKill` has the same fields and ends it at
once. Offer it only after `kill` did not help.

`started` comes from the process in the list. A PID can be given to another process at any time, and this
makes sure that you do not hit that one. `done` means that the process was asked, not that it is gone. It
is gone when its PID is in `gone`.

Pocketop never ends itself, the first process or a part of the kernel.

### restartService

```json
{ "id": 13, "request": { "type": "restartService", "name": "nginx.service" } }
```

`name` is the one from `services`. The reply comes when the service runs again, or did not manage to,
which can take a while. One that is stopped is started. On Linux, that mostly needs `sudo pocketop`.

## Alerts

These need the agent. [Alerts](alerts.md) explains rules, conditions and receivers.

The request `alerts` gives all that are firing. You rarely need it, because the
[message](#alerts-by-themselves) brings them without asking:

```json
{ "id": 20, "request": { "type": "alerts" } }
{ "type": "reply", "id": 20, "reply": { "type": "alerts", "value": [] } }
```

### Rules

`alertRules` lists them all, also those that are turned off:

```json
{ "id": 21, "request": { "type": "alertRules" } }
{ "type": "reply", "id": 21, "reply": { "type": "alertRules", "value": [{
  "settings": {
    "name": "disk almost full", "when": "disk.used_percent > 90 and disk.free_bytes < 10GB",
    "severity": "warning", "lasting": "10m", "cooldown": "1d",
    "except": ["/boot", "/boot/efi", "/efi"], "notify": null, "message": null
  },
  "source": "preset", "on": true, "goesTo": ["phone"]
}] } }
```

| `source` | Comes from | Can be changed here |
|---|---|---|
| `preset` | Pocketop | yes, it then becomes `changed` |
| `changed` | Pocketop, and somebody changed it | yes. Removing it brings the original back |
| `own` | Somebody made it, here or in the app | yes |
| `file` | The config file | no, only there |

`setRule` makes a rule. To change one, put its old name into `before`, because the name itself can change
too:

```json
{ "id": 22, "request": { "type": "setRule", "before": null, "rule": {
  "name": "busy", "when": "cpu.used_percent > 90", "severity": "warning", "lasting": "5m", "except": []
} } }
{ "id": 23, "request": { "type": "switchRule", "name": "busy", "on": false } }
{ "id": 24, "request": { "type": "removeRule", "name": "busy" } }
```

`name`, `when`, `severity` and `except` are required. A [condition](alerts.md#conditions) with a mistake is
refused. The reason has several lines and points at the place, so show it in a font of fixed width:

```text
unknown `cpu`. Possible: `cpu.used_percent`, `cpu.core_used_percent`, `cpu.load`
    cpu > 90
    ^^^
```

### Receivers

```json
{ "id": 25, "request": { "type": "receivers" } }
{ "type": "reply", "id": 25, "reply": { "type": "receivers", "value": [{ "name": "phone", "kind": "ntfy", "inFile": false }] } }
```

Addresses and tokens are never shown, not even to you. Those with `inFile` can only be changed in the
config file.

```json
{ "id": 26, "request": { "type": "setReceiver", "name": "phone", "replace": false, "receiver": { "type": "ntfy", "url": "https://ntfy.sh/my-secret-topic" } } }
{ "id": 27, "request": { "type": "testReceiver", "name": "phone" } }
{ "id": 28, "request": { "type": "removeReceiver", "name": "phone" } }
```

`replace` allows to take the place of one that has the name already. `testReceiver` sends a message and
answers when it arrived or failed, after up to 30 seconds. The kinds are `ntfy`, `telegram`, `discord`, `slack`,
`gotify`, `email` and `webhook`. `ReceiverSettings` below has the fields of each.

## Paired devices

The same as the [commands](commands.md#paired-devices) of these names. They need the agent and
`[remote]` in the config. Otherwise they fail and say so. Giving a right needs an administrator. Without
one, the reply is `denied`.

```json
{ "id": 30, "request": { "type": "pair", "route": "tailscale", "permissions": { "kill": false, "services": false, "alerts": false } } }
{ "type": "reply", "id": 30, "reply": { "type": "pairing", "value": { "link": "pocketop://pair?v=1&h=100.64.0.7:7677&f=…&c=…&n=workstation", "expires": 1767225900000 } } }
{ "id": 31, "request": { "type": "devices" } }
{ "type": "reply", "id": 31, "reply": { "type": "devices", "value": [{
  "id": "63f2f2255d2f", "name": "Pixel 9", "permissions": { "kill": false, "services": false, "alerts": true },
  "paired": 1767000000000, "lastSeen": 1767225000000, "online": false
}] } }
{ "id": 32, "request": { "type": "setPermissions", "device": "63f2f2255d2f", "permissions": { "kill": false, "services": false, "alerts": false } } }
{ "id": 33, "request": { "type": "revoke", "device": "63f2f2255d2f" } }
```

Show the `link` as a QR code. It works once and is as good as a password, so do not store it.

## Versions

New requests, messages and fields can come at any time, so **ignore what you do not know**. When
something existing changes or goes away, the version goes up. It is `1` now. A frontend says in
`frontend.toml` which one it was made for, and Pocketop refuses to open one that does not fit.

To find out if a request exists, send it. An older Pocketop answers `failed`.

The list below is made from the source code, so it is always complete. `pocketop frontend new` writes
the same one as `protocol.d.ts`, for your version of Pocketop.

## All types

```ts
export type Alert = {
  rule: string;
  /** Which disk, sensor, process or service. Empty when there is only one. */
  subject: string;
  severity: Severity;
  message: string;
  /** Unix milliseconds since it is firing. */
  since: number;
};

export type AlertRule = {
  settings: RuleSettings;
  source: RuleSource;
  on: boolean;
  /** Names of the receivers it goes to, after the routes of the config file. */
  goesTo: Array<string>;
};

export type Battery = {
  /** 0 to 100. */
  percent: number;
  state: BatteryState;
  /** Power going in or out right now. */
  watts: number | null;
  /** Until empty when discharging, until full when charging. */
  secondsLeft: number | null;
};

export type BatteryState = "charging" | "discharging" | "full" | "idle";

/** Client to agent. Every call gets exactly one [`Message::Reply`] with the same ID. */
export type Call = { id: number; request: Request };

export type Connection = {
  protocol: PortProtocol;
  local: string;
  remote: string;
  /** As the system calls it, such as `ESTABLISHED`. */
  state: string;
};

export type Container = {
  /** Short ID. */
  id: string;
  name: string;
  image: string;
  running: boolean;
  /** As the engine says it, such as `Up 3 hours (healthy)`. */
  status: string;
  /** Percent of one core. */
  cpu: number | null;
  memory: number | null;
};

export type Cpu = {
  model: string;
  /** Percent of the whole machine, 0 to 100. */
  usage: number;
  /** Percent per logical core, 0 to 100. */
  cores: Array<number>;
  /** 1, 5 and 15 minute load averages. Windows has none. */
  load: [number, number, number] | null;
};

export type Device = {
  id: string;
  name: string;
  permissions: Permissions;
  /** Unix milliseconds. */
  paired: number;
  lastSeen: number | null;
  online: boolean;
};

export type Disk = {
  mount: string;
  total: number;
  used: number;
  /** Bytes per second. */
  readRate: number;
  writeRate: number;
};

/** Something that happened, as opposed to something that was measured. */
export type Event = {
  time: number;
  kind: EventKind;
  severity: Severity;
  /** The service, container, port, rule or device it is about. */
  subject: string;
  message: string;
};

export type EventKind =
  | "agent"
  | "service"
  | "container"
  | "port"
  | "alertFiring"
  | "alertResolved"
  | "device"
  | "action";

export type Gpu = {
  name: string;
  /** Powered down by the system. Reading it would wake it and drain the battery. */
  asleep: boolean;
  /** 0 to 100. */
  usage: number | null;
  memoryUsed: number | null;
  memoryTotal: number | null;
  celsius: number | null;
  watts: number | null;
};

export type GroupBy = "app" | "user" | "service" | "container" | "remote";

export type HistoryQuery = {
  range: TimeRange;
  /** Upper limit for the points per series. The agent picks the best tier for it. */
  points: number;
  metrics: Array<Metric>;
};

export type LogLine = {
  /** Unix milliseconds. */
  time: number;
  severity: Severity;
  /** The service or program that wrote it. */
  source: string;
  message: string;
};

export type LogQuery = {
  /** Only this service. */
  service: string | null;
  /** Only lines after this time, in Unix milliseconds. */
  after: number | null;
  /** Only lines before this time, in Unix milliseconds. */
  before: number | null;
  /** At most this many of the newest lines. */
  limit: number;
};

/** Bytes. */
export type Memory = { total: number; used: number; swapTotal: number; swapUsed: number };

/** Agent to client. */
export type Message =
  | { type: "reply"; id: number; reply: Reply }
  | { type: "update"; update: Update }
  | { type: "alerts"; alerts: Array<Alert> }
  | {
      type: "source";
      /**
       * False when there is no agent. Then there is no history, there are no alerts, and
       * network use per process is not measured.
       */
      agent: boolean;
      /** Why the agent cannot be used, when it is there but does not work. */
      problem: string | null;
    };

/** A number the machine reports. One metric can have several readings, one per label. */
export type Metric =
  | "cpu.used_percent"
  | "cpu.core_used_percent"
  | "cpu.load"
  | "memory.used_percent"
  | "memory.used_bytes"
  | "swap.used_percent"
  | "disk.used_percent"
  | "disk.free_bytes"
  | "disk.read_rate"
  | "disk.write_rate"
  | "network.down_rate"
  | "network.up_rate"
  | "temperature.celsius"
  | "gpu.used_percent"
  | "gpu.memory_used_percent"
  | "gpu.celsius"
  | "gpu.watts"
  | "battery.percent"
  | "battery.watts"
  | "battery.discharging";

/**
 * Which metrics to collect. Everything is off by default, so a caller pays only for what it
 * asks.
 */
export type Needs = {
  cpu: boolean;
  memory: boolean;
  disks: boolean;
  networks: boolean;
  temperatures: boolean;
  batteries: boolean;
  gpus: boolean;
  processes: boolean;
  services: boolean;
  containers: boolean;
  ports: boolean;
};

export type Network = {
  name: string;
  /**
   * False for loopback, bridges, containers and VPNs. Their traffic also passes through a
   * physical interface, so adding both would count it twice.
   */
  physical: boolean;
  /** Bytes per second. */
  downRate: number;
  upRate: number;
  /** Bytes since the interface came up. */
  downTotal: number;
  upTotal: number;
};

export type Pairing = {
  /** Works once. The QR code shows the same text. */
  link: string;
  /** Unix milliseconds. */
  expires: number;
};

export type Permissions = {
  /** End processes. */
  kill: boolean;
  /** Restart services. */
  services: boolean;
  /** Change alert rules and receivers. */
  alerts: boolean;
};

export type Point = {
  /** Start of the interval. Intervals without data are left out. */
  time: number;
  average: number;
  peak: number;
};

/** A port that something listens on. */
export type Port = {
  protocol: PortProtocol;
  address: string;
  port: number;
  /** Unknown when it belongs to another user and this one may not look. */
  pid: number | null;
  process: string | null;
};

export type PortProtocol = "tcp" | "udp";

export type Process = {
  pid: number;
  parent: number | null;
  name: string;
  /** Program and arguments, or the name when the system does not share them. */
  command: string;
  user: string;
  /** The service it belongs to: a systemd unit or a Windows service. */
  service: string | null;
  /** Name of its container, or the short ID when the name is not known. */
  container: string | null;
  /** Percent of one core, so a busy multi-threaded process passes 100. */
  cpu: number;
  memory: number;
  /** Bytes per second. */
  readRate: number;
  writeRate: number;
  /** Bytes per second over the network. Nothing when it is not measured. */
  downRate: number | null;
  upRate: number | null;
  /** Unix seconds. */
  started: number;
};

export type ProcessChanges = {
  /** New processes, and those that changed. */
  changed: Array<Process>;
  /** PIDs that no longer exist. */
  gone: Array<number>;
};

/** Everything the current user may see. What is missing was not permitted or does not exist. */
export type ProcessDetails = {
  /** Full path of the program. */
  program: string | null;
  directory: string | null;
  /** The full command line. */
  command: string;
  threads: number | null;
  /** PID and name, from the direct parent up to the first process. */
  parents: Array<[number, string]>;
  /** Paths of open files, without sockets and pipes. */
  files: Array<string> | null;
  ports: Array<Port>;
  connections: Array<Connection>;
};

/** What one process used during an interval. Amounts, not rates, so they can be added up. */
export type ProcessUsage = {
  pid: number;
  /** Unix seconds. */
  started: number;
  parent: number | null;
  name: string;
  command: string;
  user: string;
  service: string | null;
  container: string | null;
  /** Milliseconds of CPU time. One busy core uses 1000 per second. */
  cpuMs: number;
  /** Bytes at the end of the interval. */
  memory: number;
  readBytes: number;
  writtenBytes: number;
  downBytes: number;
  upBytes: number;
};

/** The processes at one moment in the past. */
export type ProcessesAt = {
  range: TimeRange;
  /** False when only 15-minute totals are left. Then an entry is an app and has no PID. */
  exact: boolean;
  processes: Array<ProcessUsage>;
};

export type Reading = {
  metric: Metric;
  /** Which disk, interface, sensor or core. Empty when there is only one. */
  label: string;
  value: number;
};

export type ReceiverInfo = {
  name: string;
  /** The `type` of [`ReceiverSettings`]. Addresses and tokens are never sent. */
  kind: string;
  /** From the config file, and can only be changed there. */
  inFile: boolean;
};

/**
 * How to reach a receiver. Goes only from a client to the agent, never back. Unlike in the config
 * file, a secret is always the text itself: otherwise a client could make the agent read any file
 * and send it somewhere.
 */
export type ReceiverSettings =
  | {
      type: "ntfy";
      /** With the topic, such as `https://ntfy.sh/my-topic`. */
      url: string;
      token: string | null;
    }
  | { type: "telegram"; token: string; chat: string }
  | { type: "discord"; url: string }
  | { type: "slack"; url: string }
  | { type: "gotify"; url: string; token: string }
  | {
      type: "email";
      host: string;
      port: number | null;
      user: string | null;
      password: string | null;
      from: string;
      to: Array<string>;
    }
  | { type: "webhook"; url: string; body: string | null };

export type RemoteUsage = {
  /** Name of the program. */
  name: string;
  address: string;
  downBytes: number;
  upBytes: number;
};

export type Reply =
  | { type: "done" }
  | { type: "status"; value: Status }
  | { type: "history"; value: Array<Series> }
  | { type: "processesAt"; value: ProcessesAt }
  | { type: "usage"; value: Array<UsageTotal> }
  | { type: "events"; value: Array<Event> }
  | { type: "alerts"; value: Array<Alert> }
  | { type: "alertRules"; value: Array<AlertRule> }
  | { type: "receivers"; value: Array<ReceiverInfo> }
  | { type: "pairing"; value: Pairing }
  | { type: "devices"; value: Array<Device> }
  | { type: "processDetails"; value: ProcessDetails }
  | { type: "logs"; value: Array<LogLine> }
  | { type: "denied" }
  | { type: "failed"; value: string };

export type Request =
  | { type: "watch"; needs: Needs }
  | { type: "status" }
  | { type: "history"; query: HistoryQuery }
  | { type: "processesAt"; time: number }
  | {
      type: "usage";
      range: TimeRange;
      by: GroupBy;
      /** Only this program, such as to see which addresses it talked to. */
      app: string | null;
    }
  | { type: "events"; range: TimeRange; kinds: Array<EventKind>; limit: number }
  | { type: "alerts" }
  | { type: "alertRules" }
  | { type: "receivers" }
  | { type: "setRule"; before: string | null; rule: RuleSettings }
  | { type: "removeRule"; name: string }
  | { type: "switchRule"; name: string; on: boolean }
  | {
      type: "setReceiver";
      name: string;
      replace: boolean;
      receiver: ReceiverSettings;
    }
  | { type: "removeReceiver"; name: string }
  | { type: "kill"; pid: number; started: number }
  | { type: "restartService"; name: string }
  | { type: "forceKill"; pid: number; started: number }
  | { type: "processDetails"; pid: number }
  | { type: "logs"; query: LogQuery }
  | { type: "testReceiver"; name: string }
  | { type: "pair"; route: Route | null; permissions: Permissions }
  | { type: "devices" }
  | { type: "setPermissions"; device: string; permissions: Permissions }
  | { type: "revoke"; device: string };

export type Route = "tailscale" | "lan";

/** What a person fills in. Times are texts such as `5m`, and the default when missing. */
export type RuleSettings = {
  name: string;
  /** Such as `disk.used_percent > 90`. */
  when: string;
  severity: Severity;
  /** How long it must hold. `for` in the config file. */
  lasting: string | null;
  /** Time between two messages about the same thing. */
  cooldown: string | null;
  /** Names of disks, services and so on to leave out. */
  except: Array<string>;
  /** Names of receivers. When missing, the routes of the config file decide. */
  notify: Array<string> | null;
  /** Replaces the text of the alert. */
  message: string | null;
};

export type RuleSource = "preset" | "changed" | "own" | "file";

export type Series = { metric: Metric; label: string; points: Array<Point> };

export type Service = {
  /** What the system calls it, such as `nginx.service` or `Spooler`. */
  name: string;
  description: string;
  state: ServiceState;
  pid: number | null;
  /** Whether it starts with the system. */
  enabled: boolean | null;
  memory: number | null;
  restarts: number | null;
  /** Unix milliseconds of the last state change. */
  since: number | null;
};

export type ServiceState = "running" | "stopped" | "failed" | "changing";

export type Severity = "info" | "warning" | "critical";

/** One reading of the machine. Metrics that were not in [`Needs`] stay empty. */
export type Snapshot = {
  /** Unix milliseconds. */
  time: number;
  uptimeSecs: number;
  cpu: Cpu | null;
  memory: Memory | null;
  disks: Array<Disk>;
  networks: Array<Network>;
  temperatures: Array<Temperature>;
  batteries: Array<Battery>;
  gpus: Array<Gpu>;
  processes: Array<Process>;
  services: Array<Service>;
  containers: Array<Container>;
  ports: Array<Port>;
};

export type Status = {
  version: string;
  hostName: string;
  /** Such as `Arch Linux` or `Windows 11 Pro`. */
  system: string;
  /** Unix milliseconds. */
  started: number;
  /** Percent of one core over the last minutes. */
  cpu: number;
  memory: number;
  databaseBytes: number;
  /** Start of the oldest record. */
  oldest: number | null;
  clients: number;
  /** Where paired devices connect, when remote access is on. */
  address: string | null;
  /** What is missing and why, such as network use per process without permission. */
  problems: Array<string>;
};

export type Temperature = { label: string; celsius: number; critical: number | null };

export type TimeRange = { from: number; to: number };

/** What changed since the update before. Missing sections did not change. */
export type Update = {
  time: number;
  uptimeSecs: number;
  cpu: Cpu | null;
  memory: Memory | null;
  disks: Array<Disk> | null;
  networks: Array<Network> | null;
  temperatures: Array<Temperature> | null;
  batteries: Array<Battery> | null;
  gpus: Array<Gpu> | null;
  processes: ProcessChanges | null;
  services: Array<Service> | null;
  containers: Array<Container> | null;
  ports: Array<Port> | null;
};

/** Everything one group used in a range, for questions such as "what used the network". */
export type UsageTotal = {
  name: string;
  cpuMs: number;
  memoryAverage: number;
  memoryPeak: number;
  readBytes: number;
  writtenBytes: number;
  downBytes: number;
  upBytes: number;
};
```
