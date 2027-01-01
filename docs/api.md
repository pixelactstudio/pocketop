---
title: Data and requests
description: Everything that pocketop api takes and gives, with an example of each
---

`pocketop api` is the way to all data and actions of Pocketop, for [faces](faces.md), scripts
and programs of any kind. This page has every request, every message and every type. To learn how to
make a face with them, start with [Build a face](build-a-face.md).

There is no web address and no port. You start `pocketop api` as a program, write to its input and
read from its output, one JSON text per line:

```sh
echo '{"id":1,"request":{"type":"status"}}' | pocketop api
```

## At a glance

| Request | Gives you | Needs the agent |
|---|---|---|
| [`watch`](#watch) | Live numbers about every second: processor, memory, disks, network, sensors, fans, battery, graphics cards, processes, the busiest programs, services, containers, ports | no |
| [`status`](#status) | The agent and the machine: version, name, system, kernel, addresses, what is missing | yes |
| [`history`](#history) | One or more metrics over any time of the last year | yes |
| [`processesAt`](#processesat) | What ran at one moment in the past | yes |
| [`usage`](#usage) | Who used what in a time: by app, user, service, container or remote address | yes |
| [`usageOver`](#usageover) | The same for a few names in steps, ready for a graph | yes |
| [`runs`](#runs) | Every start and end of a program | yes |
| [`events`](#events) | What happened: services, containers, ports, crashes, alerts, devices | yes |
| [`processDetails`](#processdetails) | Path, folder, files, ports, connections and control group of one process | no |
| [`logs`](#logs) | The journal or the event log | no |
| [`logActivity`](#logactivity) | How many lines the log has in each minute, and how many are warnings and errors | no |
| [`names`](#names) | The names that belong to addresses | no |
| [`kill`, `forceKill`](#kill-and-forcekill) | Ends a process | no |
| [`restartService`](#restartservice) | Restarts a service | no |
| [`alerts`](#alerts) | What is firing now | yes |
| [`why`](#why) | What is out of the ordinary, and which programs cause it | yes |
| [`whyAt`](#whyat) | What happened around a moment in the past | yes |
| [`alertRules`, `setRule`, `switchRule`, `removeRule`](#rules) | Lists and changes the alert rules | yes |
| [`receivers`, `setReceiver`, `removeReceiver`, `testReceiver`](#receivers) | Lists and changes where alerts go | yes |
| [`recording`, `setRecording`](#what-is-recorded) | Shows and changes what is recorded, and for how long | yes |
| [`telemetry`, `setTelemetry`, `telemetryReport`](#usage-data-and-crash-reports) | Shows and changes what is sent to the makers of Pocketop | yes |
| [`pairingOptions`, `pair`, `devices`, `setPermissions`, `revoke`](#paired-devices) | Phones that may connect | yes |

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
  in a shell is enough to get an answer, and a face that ends takes it along.
- **Settings that are `null` in the types** can be left out of a request, and so can everything in `needs` and
  `permissions`, which then counts as `false`. All else has to be there, also an empty list such as
  `"except": []`.
- **Text is UTF-8.** A line can be long: all processes of a machine are easily several hundred KB.

### Units

| What | Unit |
|---|---|
| Times | Unix milliseconds. Only `started` of a process is in Unix seconds, except in `runs` |
| Sizes | Bytes. For people, divide by 1024 |
| Rates, such as `downRate` | Bytes per second |
| Percent of the machine, a disk or a card | 0 to 100 |
| `cpu` of a process, service or container | Percent of one core, so three busy cores are 300 |
| `cpuMs` | Milliseconds of processor time. One busy core uses 1000 per second |
| Temperature | Degrees Celsius |
| `watts`, `rpm` | Watts, turns per minute |

What each number means exactly, and why it can differ from other tools, is in
[Calculations](calculations.md).

### Reply

The `type` of a reply says what is in its `value`. Most have the name of the request. These four are
special:

| Reply | Means |
|---|---|
| `done` | It worked, and there is nothing to tell. For `watch` and everything that changes something |
| `pairingOptions`, `pairing` | The answers to `pairingOptions` and `pair` |
| `failed` | It did not work. `value` is a sentence for the user, so show it |
| `denied` | This needs an administrator. Only requests about paired devices and `setRecording` get it |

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
{ "type": "source", "agent": true, "problem": null, "level": 9 }
{ "type": "source", "agent": false, "problem": null, "level": 9 }
```

`agent` is `false` when there is none. Then `pocketop api` reads the machine itself, with your rights:

- `watch`, `processDetails`, `logs`, `logActivity`, `names`, `kill`, `forceKill` and `restartService` work as
  always.
- All other requests fail and say how to install the agent. Do not count on them, and ask again when
  a `source` with `"agent": true` arrives.
- `downRate` and `upRate` of processes are `null`, because only the agent can measure them. `busiest` is
  `null` too, and mostly also `watts` of the processor.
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
| `cpu` | [`Cpu`](#all-types) | Model, use of the machine and of each core, load. `watts` only when the hardware tells it, on Windows with [LibreHardwareMonitor](install.md#sensors-on-windows) |
| `memory` | `Memory` | Memory and swap |
| `disks` | List of `Disk` | Size, use, and what is read and written |
| `networks` | List of `Network` | Add up only those with `physical`, or VPNs and containers count twice |
| `temperatures` | List of `Temperature` | Every sensor. `critical` when the hardware names a limit |
| `batteries` | List of `Battery` | Charge, state, watts, seconds left, and how worn it is |
| `gpus` | List of `Gpu` | A card that is `asleep` has no values. `programs` has the memory of the card that each program uses, when the driver tells it |
| `processes` | `ProcessChanges` | The expensive one. Only changes arrive, see below |
| `services` | List of `Service` | systemd units, Windows services or launchd jobs |
| `containers` | List of `Container` | Docker or Podman |
| `ports` | List of `Port` | What listens on a port, and for whom |
| `fans` | List of `Fan` | On Linux, and on Windows with [LibreHardwareMonitor](install.md#sensors-on-windows) |
| `busiest` | `Busiest` | The programs that use the most, for a screen that does not list all processes. Needs the agent |

What is missing in `needs` counts as `false`. A new `watch` replaces the one before, and one with nothing
in it stops the numbers.

The agent also takes `services` next to `needs`, with up to 50 names: then `services` in the updates has
only those. `pocketop api` does not pass the names on, and gives all services.

Then `update` messages arrive, about one per second:

```json
{ "type": "update", "update": {
  "time": 1767225600000, "uptimeSecs": 515008,
  "cpu": { "model": "AMD Ryzen 7 7700X", "usage": 12.5, "cores": [30.5, 8, 4.25, 7.25], "load": [1.52, 1.38, 1.2], "watts": 42.5, "clockMhz": 4210, "ioWait": 0.4, "steal": 0 },
  "memory": { "total": 33554432000, "used": 12884901888, "swapTotal": 8589934592, "swapUsed": 0, "cache": 9663676416, "free": 4294967296 },
  "disks": null, "networks": null, "temperatures": null, "batteries": null, "gpus": null,
  "processes": null, "services": null, "containers": null, "ports": null, "fans": null, "busiest": null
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
  "services": null, "containers": null, "ports": null, "fans": null, "busiest": null
} }
```

After each new `watch`, everything starts from nothing, so empty the map.

**The busiest programs** cost much less than all processes. `programs` has up to six for each of processor,
memory, disk and network, and each program only once. Its processes are added up, and `processes` next to it
says how many the machine has. Sort by what you show:

```json
{ "type": "update", "update": {
  "time": 1767225602000, "uptimeSecs": 515010,
  "cpu": null, "memory": null, "disks": null, "networks": null, "temperatures": null, "batteries": null,
  "gpus": [{
    "name": "NVIDIA GeForce RTX 4070", "asleep": false, "usage": 34, "memoryUsed": 3221225472, "memoryTotal": 12878610432,
    "celsius": 51, "watts": 68.5, "programs": [{ "name": "blender", "memory": 2415919104 }]
  }],
  "processes": null, "services": null, "containers": null, "ports": null,
  "fans": [{ "label": "nct6798 CPU Fan", "rpm": 940 }],
  "busiest": { "processes": 217, "programs": [{
    "name": "blender", "user": "anna", "service": null, "container": null, "processes": 3,
    "cpu": 77.75, "memory": 786456576, "readRate": 4096, "writeRate": 966656, "downRate": 0, "upRate": 0
  }] }
} }
```

Three more things:

- **A slow reader gets fewer updates,** not old ones. Changes add up until you have read the last line.
- **Without the agent,** the first update has no real rates yet, because a rate needs two readings. Rates are
  zero in it. The next one follows quickly. So for a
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
| `cpu.watts` | Watts, when the hardware tells it. On Windows with [LibreHardwareMonitor](install.md#sensors-on-windows) | |
| `memory.used_percent`, `memory.used_bytes` | 0 to 100, bytes | |
| `swap.used_percent` | 0 to 100 | |
| `disk.used_percent`, `disk.free_bytes` | 0 to 100, bytes | Where it is mounted |
| `disk.read_rate`, `disk.write_rate` | Bytes per second | Where it is mounted |
| `disk.busy_percent` | 0 to 100: the time in which the disk had something to do. Not on macOS | Where it is mounted |
| `disk.inodes_used_percent` | 0 to 100. Only on Linux, and not where the number of files has no limit | Where it is mounted |
| `disk.failing` | 1 when a drive says that it is failing, otherwise 0. Only where the [health is known](calculations.md#disk-health) | Where it is mounted |
| `disk.wear_percent` | How much of the life of an SSD is used. Can pass 100 | Where it is mounted |
| `network.down_rate`, `network.up_rate` | Bytes per second | Interface, only physical ones |
| `temperature.celsius` | °C | Sensor |
| `fan.rpm` | Turns per minute. Only on Linux | Fan |
| `gpu.used_percent`, `gpu.memory_used_percent` | 0 to 100 | Name of the card |
| `gpu.celsius`, `gpu.watts` | °C, watts | Name of the card |
| `battery.percent`, `battery.watts` | 0 to 100, watts | Number of the battery |
| `battery.discharging` | 1 while it runs down, otherwise 0 | Number of the battery |
| `battery.health_percent` | 0 to 100. What a full battery holds of its original capacity, where the system tells it | Number of the battery |
| `battery.cycles` | How many charge cycles it has been through, where the battery counts them | Number of the battery |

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
| `service` | systemd unit, Windows service or launchd job |
| `container` | Container |
| `remote` | Address that programs talked to. Only `downBytes` and `upBytes` count |

`app` limits it to one program. With `by` set to `remote`, that answers "whom did this program talk to?":

```json
{ "id": 5, "request": { "type": "usage", "range": { "from": 1767139200000, "to": 1767225600000 }, "by": "remote", "app": "firefox" } }
```

The order is not promised, so sort by what you show. An entry called `other` has what was too small to
be listed, or belongs to no service or container.

### usageOver

What a few apps, services or others used, in steps. With `usage` you find out who used the most, and with this
you draw when:

```json
{ "id": 8, "request": { "type": "usageOver", "query": {
  "range": { "from": 1767182402831, "to": 1767182416241 }, "by": "app", "names": ["backup"], "points": 4
} } }
{ "type": "reply", "id": 8, "reply": { "type": "usageOver", "value": [{ "name": "backup", "points": [
  { "time": 1767182402831, "lasting": 2569, "cpuMs": 46, "memory": 5619208, "readBytes": 0, "writtenBytes": 0, "downBytes": 0, "upBytes": 0 },
  { "time": 1767182405400, "lasting": 4470, "cpuMs": 306, "memory": 3290285, "readBytes": 0, "writtenBytes": 0, "downBytes": 0, "upBytes": 0 },
  { "time": 1767182409870, "lasting": 4470, "cpuMs": 0, "memory": 1883859, "readBytes": 0, "writtenBytes": 0, "downBytes": 0, "upBytes": 0 }
] }] } }
```

| Field | |
|---|---|
| `by` | As in [`usage`](#usage) |
| `names` | Up to 10, as `usage` gives them. `other` is no name here |
| `points` | The most you want per series, up to 2000 |

- These are amounts, only `memory` is an average. For percent of one core, divide `cpuMs` by `lasting`,
  times 100. For a rate, divide the bytes by `lasting`, times 1000.
- `lasting` is how much of the step was recorded, in milliseconds. Steps without records are left out, so
  draw a gap there.

### runs

Every process of a program that ran in a time, the one that started last first. It answers "when did my
backup run, and how long did it take?":

```json
{ "id": 16, "request": { "type": "runs", "range": { "from": 1767139200000, "to": 1767225600000 }, "app": "backup", "limit": 10 } }
{ "type": "reply", "id": 16, "reply": { "type": "runs", "value": [
  { "pid": 127423, "started": 1767182406000, "ended": 1767182410676, "exact": true, "cpuMs": 306, "memoryPeak": 5783552 },
  { "pid": 127380, "started": 1767182402000, "ended": 1767182404677, "exact": false, "cpuMs": 92, "memoryPeak": 5783552 }
] } }
```

| Field | |
|---|---|
| `app` | The program, as `usage` calls it |
| `limit` | At most this many, up to 200 |

`ended` is `null` while it still runs. When `exact` is `true`, the process ended right then. Otherwise nobody
saw the end: `ended` is when the process was last seen, and it went on for up to one `everyProcesses` after that,
or for longer if the agent itself stopped. Only Linux 5.11 or newer [tells the end](how-it-works.md#how-programs-end).

Unlike in the list of processes, `started` is in milliseconds here. The last minute can be missing, because it is
not written yet.

### events

What happened, newest first:

```json
{ "id": 6, "request": { "type": "events", "range": { "from": 1767139200000, "to": 1767225600000 }, "kinds": ["service", "alertFiring"], "limit": 50 } }
{ "type": "reply", "id": 6, "reply": { "type": "events", "value": [{
  "time": 1767222000000, "kind": "alertFiring", "severity": "warning",
  "subject": "disk almost full", "message": "/home is 93% full, 7.9 GB free", "about": "/home"
}, {
  "time": 1767201000000, "kind": "service", "severity": "warning",
  "subject": "nginx.service", "message": "nginx.service has failed", "about": null
}] } }
```

| Field | |
|---|---|
| `kinds` | `agent`, `service`, `container`, `port`, `alertFiring`, `alertResolved`, `device`, `action`, `crash` and `outOfMemory`. Empty means all. More can come, so show a kind that you do not know by its `message` |
| `limit` | At most this many, up to 1000. For more, ask again with `to` set to the oldest `time` you have |

For an alert, `subject` is the name of the rule, and `about` which disk, sensor, process or service it was.

A `crash` is a program that ended by its own error, and `outOfMemory` one that the kernel ended because memory ran
out. Both have the severity `warning` and come from Linux 5.11 or newer. Windows and macOS have only `crash`. On
Windows that includes a program that was closed because it did not answer. `subject` is the program, and `about` its
container, or else its service, or `null`, as always on Windows and macOS. `time` is the exact end. When a program
does this again and again, one event stands for many: the `message` has the number, and `time` is the last one.

```json
{ "type": "reply", "id": 6, "reply": { "type": "events", "value": [{
  "time": 1767201000000, "kind": "crash", "severity": "warning", "subject": "Xorg", "about": "sddm.service",
  "message": "Xorg of sddm.service crashed: it used memory that is not its own (SIGSEGV). It was process 1234"
}] } }
```

### status

The agent itself, and the machine it runs on:

```json
{ "id": 7, "request": { "type": "status" } }
{ "type": "reply", "id": 7, "reply": { "type": "status", "value": {
  "version": "0.2.0", "hostName": "workstation", "system": "Arch Linux", "kernel": "6.18.2-arch1-1",
  "started": 1766710600000, "cpu": 0.2, "memory": 17825792, "databaseBytes": 88080384,
  "oldest": 1735689600000, "clients": 1, "address": null,
  "addresses": ["192.168.1.20"], "utcOffset": 60, "update": "1.2.0",
  "problems": ["Network use per process needs more rights."],
  "fingerprint": "-KvvzfYJ1rpXfDdy2U2EAOO2ZnEvNJJcJW-mZPkA7gY"
} } }
```

`oldest` is where a view of the past can begin. `problems` lists what is missing and why, so show it
somewhere. `address` is where paired devices connect, if that is on, and `addresses` are all that the machine has.
`utcOffset` is how many minutes the clock on its wall is ahead of UTC now. `update` is the version of a newer release, or `null`.
`fingerprint` is the certificate that devices recognize the machine by, or `null` when access for devices is off.

### why

What the machine does out of the ordinary, as [`pocketop why`](commands.md#what-is-going-on) says it: the last 10
minutes against the seven days before.

```json
{ "id": 8, "request": { "type": "why" } }
{ "type": "reply", "id": 8, "reply": { "type": "why", "value": {
  "recorded": true, "known": 604800000,
  "unusual": [{
    "metric": "cpu.used_percent", "says": "The processor was 75% busy", "usual": "19%",
    "programs": [{ "name": "rustc", "now": "300% of one core", "usual": "2% of one core" }]
  }],
  "ordinary": []
} } }
```

`usual` is what a reading stays below for 95% of the time. `known` is the history that this comes from, in
milliseconds. When `recorded` is `false` (nothing from the last 10 minutes) or `known` is under an hour, nothing
is compared and both lists are empty, so check these two before you say that all is ordinary. `ordinary` has
the processor and the memory when they are not unusual. `programs` are known for a metric, not for each disk or
interface, so they are on its last finding. Alerts and events are not part of it.

### whyAt

What happened around a moment in the past, as [`pocketop why --at`](commands.md#what-happened-back-then)
says it: the five minutes before `time` and the five after it. `time` is in Unix milliseconds. A time in
the future, or before the history, gets `failed` with a sentence that says so.

```json
{ "id": 9, "request": { "type": "whyAt", "time": 1790000000000 } }
{ "type": "reply", "id": 9, "reply": { "type": "whyAt", "value": {
  "range": { "from": 1789999700000, "to": 1790000300000 },
  "processesSince": 1789300000000,
  "gaps": [{ "from": 1790000200000, "to": 1790000300000 }],
  "events": [{
    "time": 1790000012000, "kind": "crash", "severity": "warning", "subject": "xserver",
    "message": "xserver of display.service crashed: it stopped itself after it found a mistake (SIGABRT). It was process 4242",
    "about": "display.service"
  }],
  "programs": [
    { "time": 1790000010000, "change": "started", "names": ["init", "devd"], "count": 16,
      "service": null, "container": "web", "newContainer": true, "before": null },
    { "time": 1790000012000, "change": "started", "names": ["xserver"], "count": 1,
      "service": "display.service", "container": null, "newContainer": false, "before": 1790000008000 }
  ],
  "leftOut": { "starts": 512, "ends": 600, "often": [{ "name": "rustc", "starts": 266 }], "events": 0 },
  "why": { "recorded": true, "known": 604800000, "unusual": [], "ordinary": [] }
} } }
```

It holds facts that are close in time, and does not say that one caused another.

- `programs` are starts and ends of programs that rarely run, at most 15 lines, oldest first: the processes of
  one container or service, or else of one program. `names` has at most three, or eight for a new container.
- `change` is `started`, `ended` (at `time`), `lastSeen` (seen for the last time at `time`, and ended before
  the next look) or `booted` (the machine came up, with `count` programs). `before` is when one like it ended
  or was last seen, at most a minute before.
- All other recorded starts and ends are only counted in `leftOut`. Of the processes that started between two
  looks at them, only the 10 that used the most are recorded.
- `processesSince` is from when on single processes are kept, or `null` without any before the end of
  `range`. With less than a day of them before `range`, `newContainer` stays `false`.
- `events` are at most 100 and those of the agent about how a gap ended. `leftOut.events` counts the rest.
- `gaps` are times with nothing recorded, such as when the machine was off. `why` is as in [`why`](#why), for
  these ten minutes against the week before them.

Lines of the log are not in the reply, because not everyone who may ask this may read them. Ask for them
with [`logs`](#logs), with `after` and `before` from `range` and `"severity": "critical"`.

An older agent does not know `whyAt`. A device sees that from a [`level`](protocol.md#levels) under 6, and
`pocketop api` then answers `failed`.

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
  "connections": [{ "protocol": "tcp", "local": "127.0.0.1:5432", "remote": "127.0.0.1:51514", "state": "ESTABLISHED" }],
  "fileCount": 1, "connectionCount": 1, "group": "/system.slice/postgresql.service"
} } }
```

What you may not see is `null`. `parents` goes from the direct parent up to the first process, and `group`
is the control group, only on Linux. `fileCount` and `connectionCount` say how many there are. Here the lists
have all of them, but a paired phone gets at most 1000 of each.

A PID can be given to another process at any time. Send `started` of the process as well, and the request
fails when it is not the same one any more:

```json
{ "id": 17, "request": { "type": "processDetails", "pid": 4242, "started": 1766710593 } }
```

### logs

The journal on Linux, the event log on Windows and the unified log on macOS, oldest first:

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
| `severity` | Only lines that are at least this severe: `warning`, or `critical` for errors |
| `search` | Only lines with this text in `message` or `source`. Upper and lower case are the same |

On Linux, a very long `message`, such as the report of a crash, is cut after 4 KB and ends with `…`. A
search looks at its first 16 KB.

A service that does not exist has no lines, and that is no mistake.

All errors about a time-out:

```json
{ "id": 18, "request": { "type": "logs", "query": { "severity": "critical", "search": "timed out", "limit": 100 } } }
```

A search can take a while in a large log. After 60 seconds, you get the newest lines that were found until
then, or `failed` when there are none.

To follow the log, ask again every second or two with `after` set to the `time` of the last line. To
scroll back, ask with `before` set to the `time` of the first one.

### logActivity

How many lines the log has in each minute. Drawn above the log, it shows where to look:

```json
{ "id": 14, "request": { "type": "logActivity", "range": { "from": 1767225420000, "to": 1767225600000 }, "service": "nginx.service" } }
{ "type": "reply", "id": 14, "reply": { "type": "logActivity", "value": [
  { "time": 1767225420000, "lines": 26, "warnings": 20, "errors": 0 },
  { "time": 1767225540000, "lines": 35, "warnings": 20, "errors": 0 }
] } }
```

`lines` counts all of them, with warnings and errors. Minutes without lines are left out. Leave `service` out for
the whole log. It counts line by line, and fails when that takes longer than 60 seconds. Then ask for a
shorter time.

### names

The names that belong to addresses, such as those of `connections` or of `usage` by `remote`:

```json
{ "id": 15, "request": { "type": "names", "addresses": ["1.1.1.1", "192.0.2.7"] } }
{ "type": "reply", "id": 15, "reply": { "type": "names", "value": [
  { "address": "1.1.1.1", "name": "one.one.one.one" },
  { "address": "192.0.2.7", "name": null }
] } }
```

Up to 50 at once, without ports. Your machine asks its resolver, as `ping` would. What has no name, or is
not known within 2 seconds, is `null`. Whoever owns an address chooses its name, so it proves nothing.

## Actions

They use your own rights, never those of the agent. **Nobody asks again, so ask in your face.** When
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
| `own` | Somebody made it, here, in the app or on the page in the browser | yes |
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
{ "type": "reply", "id": 25, "reply": { "type": "receivers", "value": [{ "name": "phone", "kind": "ntfy", "inFile": false, "problem": null }] } }
```

`problem` says why the last message did not arrive. Addresses and tokens are never shown, not even to you. Those with `inFile` can only be changed in the
config file.

```json
{ "id": 26, "request": { "type": "setReceiver", "name": "phone", "replace": false, "receiver": { "type": "ntfy", "url": "https://ntfy.sh/my-secret-topic" } } }
{ "id": 27, "request": { "type": "testReceiver", "name": "phone" } }
{ "id": 28, "request": { "type": "removeReceiver", "name": "phone" } }
```

`replace` allows to take the place of one that has the name already. `testReceiver` sends a message and
answers when it arrived or failed, after up to 30 seconds. The kinds are `ntfy`, `telegram`, `discord`, `slack`,
`gotify`, `email` and `webhook`. `ReceiverSettings` below has the fields of each.

## What is recorded

These need the agent. [Configuration](configuration.md) explains the values, which are texts such as `14d` and
`500MB`, as in the config file.

`recording` shows what is recorded, how often, and for how long:

```json
{ "id": 34, "request": { "type": "recording" } }
{ "type": "reply", "id": 34, "reply": { "type": "recording", "value": {
  "values": {
    "history": true, "temperatures": true, "gpus": true, "processes": true, "traffic": true, "services": true,
    "ports": true, "containers": true, "everySystem": "10s", "everyProcesses": "30s", "keepRaw": "2d", "keepMinute": "14d",
    "keepQuarterHour": "1y", "keepEvents": "90d", "keepAlerts": "1y", "maxSize": "500MB", "quietHours": null
  },
  "before": {
    "history": true, "temperatures": true, "gpus": true, "processes": true, "traffic": true, "services": true,
    "ports": true, "containers": true, "everySystem": "10s", "everyProcesses": "30s", "keepRaw": "2d", "keepMinute": "14d",
    "keepQuarterHour": "1y", "keepEvents": "90d", "keepAlerts": "1y", "maxSize": "500MB", "quietHours": null
  },
  "inFile": []
} } }
```

| Field | |
|---|---|
| `values` | What counts now |
| `before` | What would count without the changes that were made here or in the app |
| `inFile` | Names of the values that the config file sets to something else than the default. They can only be changed there |

`setRecording` changes it. Send all values twice: `from` as you got them, and `values` as they should be. This
one sets quiet hours:

```json
{ "id": 35, "request": { "type": "setRecording",
  "from": {
    "history": true, "temperatures": true, "gpus": true, "processes": true, "traffic": true, "services": true,
    "ports": true, "containers": true, "everySystem": "10s", "everyProcesses": "30s", "keepRaw": "2d", "keepMinute": "14d",
    "keepQuarterHour": "1y", "keepEvents": "90d", "keepAlerts": "1y", "maxSize": "500MB", "quietHours": null
  },
  "values": {
    "history": true, "temperatures": true, "gpus": true, "processes": true, "traffic": true, "services": true,
    "ports": true, "containers": true, "everySystem": "10s", "everyProcesses": "30s", "keepRaw": "2d", "keepMinute": "14d",
    "keepQuarterHour": "1y", "keepEvents": "90d", "keepAlerts": "1y", "maxSize": "500MB", "quietHours": "22:00-07:00"
  }
} }
{ "type": "reply", "id": 35, "reply": { "type": "done" } }
```

- **A shorter time or a smaller size deletes older history for good.** Nobody asks again, so ask in your
  face.
- It fails when `from` is not what counts now, because then somebody else was faster. Ask for `recording` again,
  and show the new values first.
- Quiet hours are open to everyone who may use the agent. All else needs an administrator, or the reply is
  `denied`.

## Usage data and crash reports

These need the agent. [Usage data](telemetry.md) explains what is sent, and when.

`telemetry` shows whether something is sent:

```json
{ "id": 50, "request": { "type": "telemetry" } }
{ "type": "reply", "id": 50, "reply": { "type": "telemetry", "value": {
  "usage": false, "crashes": false, "chosen": false, "asks": true, "inFile": [], "lastSent": null
} } }
```

| Field | |
|---|---|
| `usage`, `crashes` | Whether usage data and crash reports are sent |
| `chosen` | Somebody has decided. Otherwise the country does |
| `asks` | Whether nothing is sent before somebody has agreed, because of the country. `null` while the machine does not know its country yet, and then nothing is sent either |
| `inFile` | `usage` and `crashes`, as far as the config file turns them off. They can only be turned on there. With a mistake in the file, it is both |
| `lastSent` | When something was sent last |

`setTelemetry` turns them on or off. What you leave out stays as it is:

```json
{ "id": 51, "request": { "type": "setTelemetry", "usage": false, "crashes": false } }
{ "type": "reply", "id": 51, "reply": { "type": "done" } }
```

`telemetryReport` is exactly what would be sent now, as a JSON text:

```json
{ "id": 52, "request": { "type": "telemetryReport" } }
{ "type": "reply", "id": 52, "reply": { "type": "telemetryReport", "value": "{\"events\": []}" } }
```

The terminal interface sends two more. `used` counts what is used of it, by names that the agent knows, and
`crashed` tells the agent about a crash. A face has no use for them:

```json
{ "id": 53, "request": { "type": "used", "what": ["page history"] } }
{ "id": 54, "request": { "type": "crashed", "crash": { "message": "index out of bounds", "file": "src/main.rs", "line": 7 } } }
```

## Paired devices

The same as the [commands](commands.md#paired-devices) of these names. They need the agent. When
[`[remote]`](configuration.md#remote) is off in the config, they fail and say so, except `pairingOptions`, where
`enabled` is `false` then. Giving a right needs an administrator. Without one, the reply is `denied`.

```json
{ "id": 29, "request": { "type": "pairingOptions" } }
{ "type": "reply", "id": 29, "reply": { "type": "pairingOptions", "value": { "enabled": true, "networks": [
  { "route": "tailscale", "name": "tailscale", "address": "100.64.0.7" },
  { "route": "lan", "name": "lan", "address": "192.168.1.5" }
] } } }
{ "id": 30, "request": { "type": "pair", "route": null, "networks": ["tailscale", "lan"], "permissions": { "kill": false, "services": false, "alerts": false } } }
{ "type": "reply", "id": 30, "reply": { "type": "pairing", "value": { "link": "pocketop://pair?v=1&h=100.64.0.7:7677&f=…&c=…&n=workstation", "expires": 1767225900000 } } }
{ "id": 31, "request": { "type": "devices" } }
{ "type": "reply", "id": 31, "reply": { "type": "devices", "value": [{
  "id": "63f2f2255d2f", "name": "Pixel 9", "permissions": { "kill": false, "services": false, "alerts": true, "logs": false, "settings": false, "invite": false },
  "paired": 1767000000000, "lastSeen": 1767225000000, "online": false, "person": null
}] } }
{ "id": 32, "request": { "type": "setPermissions", "device": "63f2f2255d2f", "permissions": { "kill": false, "services": false, "alerts": false } } }
{ "id": 33, "request": { "type": "revoke", "device": "63f2f2255d2f" } }
```

`networks` are those that a device can use now. `pair` takes any of their names. Without `networks`, the device can use
Tailscale and the local network, as far as the machine is in them. `route` is the older way to name one of these two.
`setPermissions` sets all rights at once. `person` is a name under
[`[people]`](configuration.md#people) for a device that gets in without pairing. It cannot be changed or removed here.

Show the `link` as a QR code. It works once and is as good as a password, so do not store it. `logs` lets a phone
read the log, `settings` lets it change what is recorded, and `invite` lets it pair and remove other devices, with at
most its own rights.

## Versions

New requests, messages and fields can come at any time, so **ignore what you do not know**. When
something existing changes or goes away, the version goes up. It is `1` now. A face says in
`face.toml` which one it was made for, and Pocketop refuses to open one that does not fit.

To find out if a request exists, send it. An older Pocketop answers `failed`.

The list below is made from the source code, so it is always complete. `pocketop face new` writes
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
  /**
   * How much of its original capacity a full battery still holds, as a whole number from 0 to
   * 100. Nothing when the system does not tell.
   */
  health: number | null;
  /** How many charge cycles it has been through. Nothing when the battery does not count them. */
  cycles: number | null;
};

export type BatteryState = "charging" | "discharging" | "full" | "idle";

/** The programs that use the most of anything, each one once. */
export type Busiest = {
  /** All processes of the machine. */
  processes: number;
  programs: Array<Program>;
};

/** Client to agent. Every call gets exactly one [`Message::Reply`] with the same ID. */
export type Call = { id: number; request: Request };

export type Change = "started" | "ended" | "lastSeen" | "booted";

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
  /** What the processor draws, where it says so. */
  watts: number | null;
  /** Mean of the cores that are switched on. Not on macOS, and only read for a screen. */
  clockMhz?: number | null;
  /**
   * Percent of the time in which the cores had nothing to do but wait for a disk. Only
   * on Linux.
   */
  ioWait?: number | null;
  /** Percent of the time that the host of a virtual machine took away. Only on Linux. */
  steal?: number | null;
};

/**
 * What the terminal interface knows when it crashes. The agent takes private things out of it
 * and sends it, if crash reports are on.
 */
export type Crash = {
  message: string;
  /** Such as `crates/tui/src/app.rs`. */
  file: string;
  line: number;
  /** Addresses in the program, the innermost first. */
  frames: Array<string>;
  image: CrashImage | null;
};

/** Which program the addresses of a crash belong to. */
export type CrashImage = {
  debugId: string;
  /** Where it was loaded, and where it wanted to be. */
  address: string;
  wanted: string;
  size: number;
};

/** A program that is behind a finding. */
export type Culprit = {
  name: string;
  /** Such as `300% of one core` or `8.5 MB/s`. */
  now: string;
  /** Its average in the week before, in the same form. */
  usual: string;
};

export type Device = {
  id: string;
  name: string;
  permissions: Permissions;
  /** Unix milliseconds. */
  paired: number;
  lastSeen: number | null;
  online: boolean;
  /**
   * The name under `people` in the config file, for a device that is not paired and comes in
   * because of whose it is.
   */
  person: string | null;
};

export type Disk = {
  mount: string;
  total: number;
  used: number;
  /** Bytes per second. */
  readRate: number;
  writeRate: number;
  /** Percent of the time in which the disk had something to do. Not on macOS. */
  busy?: number | null;
  /**
   * Percent used of the files that the file system can hold. Only on Linux, and not
   * where there is no fixed number.
   */
  inodesUsedPercent?: number | null;
  /**
   * What the drives below say about themselves. Missing when it is not known, which does not
   * mean that they are well.
   */
  health?: DiskHealth | null;
};

/** The health of the drives that a disk is on (SMART). */
export type DiskHealth = {
  /**
   * What the system calls the drives that the values are about, such as `nvme0n1`: those that
   * fail, or all when none does.
   */
  drives: Array<string>;
  /** A drive says that it is failing, or about to. */
  failing: boolean;
  /**
   * Percent of the life of an SSD that is used, as its maker counts it. It can pass 100. The
   * highest one of several drives.
   */
  wearPercent?: number | null;
  /** Hours in use. The most of several drives. */
  hours?: number | null;
  /** How often an NVMe drive could not read data that it had stored. */
  mediaErrors?: number | null;
  /** Sectors of a SATA drive that are broken or could not be read. */
  badSectors?: number | null;
};

/** Something that happened, as opposed to something that was measured. */
export type Event = {
  time: number;
  kind: EventKind;
  severity: Severity;
  /** The service, container, port, rule, device or program it is about. */
  subject: string;
  message: string;
  /**
   * For an alert: which disk, sensor, process or service. The rule is in `subject`. Missing
   * for alerts that were recorded before this was kept. For a program that crashed or was
   * killed: its container, or else its service, if it has one.
   */
  about: string | null;
};

export type EventKind =
  | "agent"
  | "service"
  | "container"
  | "port"
  | "alertFiring"
  | "alertResolved"
  | "device"
  | "action"
  | "crash"
  | "outOfMemory";

export type Fan = {
  label: string;
  /** Turns per minute. */
  rpm: number;
};

/** One reading, compared with what is usual on this machine. */
export type Finding = {
  metric: Metric;
  /** Such as `The processor was 75% busy`. */
  says: string;
  /** What it stays below for 95% of the time, such as `19%`. */
  usual: string;
  /**
   * The programs that use so much more than usual that they matter, at most three. They are
   * known for a metric, not for each disk or interface, so they are on its last finding.
   * Findings with the same programs behind them list them once.
   */
  programs: Array<Culprit>;
};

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
  /**
   * How much memory of the card each program uses, the most first. Nothing when the driver does
   * not say.
   */
  programs: Array<GpuProgram> | null;
};

export type GpuProgram = { name: string; memory: number };

export type GroupBy = "app" | "user" | "service" | "container" | "remote";

export type HistoryQuery = {
  range: TimeRange;
  /** Upper limit for the points per series. The agent picks the best tier for it. */
  points: number;
  metrics: Array<Metric>;
};

/** The name that belongs to an address, as the machine finds it. */
export type HostName = { address: string; name: string | null };

export type LeftOut = {
  starts: number;
  ends: number;
  /** Of the programs that often run, those that started most, at most five. */
  often: Array<Often>;
  /** Events that did not fit in `events`: the least severe, furthest from the moment. */
  events: number;
};

export type LogLine = {
  /** Unix milliseconds. */
  time: number;
  severity: Severity;
  /** The service or program that wrote it. */
  source: string;
  message: string;
};

/** How many lines there are in one minute. */
export type LogMinute = {
  /** Start of the minute. Minutes without lines are left out. */
  time: number;
  lines: number;
  warnings: number;
  errors: number;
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
  /** Only lines that are at least this severe. */
  severity?: Severity | null;
  /**
   * Only lines with this text in the message or the source. Upper and lower case are the
   * same.
   */
  search?: string | null;
};

/** Bytes. */
export type Memory = {
  total: number;
  /** The total without what is available to programs. */
  used: number;
  swapTotal: number;
  swapUsed: number;
  /**
   * Files kept in memory and the like, which the system gives back when a program needs
   * the room.
   */
  cache?: number | null;
  /** What holds nothing at all. */
  free?: number | null;
};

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
      /** See [`LEVEL`]. Missing from an older version. */
      level: number | null;
    };

/** A number the machine reports. One metric can have several readings, one per label. */
export type Metric =
  | "cpu.used_percent"
  | "cpu.core_used_percent"
  | "cpu.load"
  | "cpu.watts"
  | "memory.used_percent"
  | "memory.used_bytes"
  | "swap.used_percent"
  | "disk.used_percent"
  | "disk.free_bytes"
  | "disk.read_rate"
  | "disk.write_rate"
  | "disk.busy_percent"
  | "disk.inodes_used_percent"
  | "disk.failing"
  | "disk.wear_percent"
  | "network.down_rate"
  | "network.up_rate"
  | "temperature.celsius"
  | "gpu.used_percent"
  | "gpu.memory_used_percent"
  | "gpu.celsius"
  | "gpu.watts"
  | "fan.rpm"
  | "battery.percent"
  | "battery.watts"
  | "battery.discharging"
  | "battery.health_percent"
  | "battery.cycles";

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
  fans: boolean;
  /** Only the programs that use the most, for a screen that does not list all processes. */
  busiest: boolean;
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
  /** IP addresses, IPv4 first, without the link-local ones of IPv6. */
  addresses?: Array<string> | null;
};

export type Often = { name: string; starts: number };

export type Pairing = {
  /** Works once. The QR code shows the same text. */
  link: string;
  /** Unix milliseconds. */
  expires: number;
};

export type PairingNetwork = {
  route: Route;
  /** `tailscale`, `lan` or the name of an interface, as `pair` takes it. */
  name: string;
  /** Of this machine, without a port. */
  address: string;
};

export type PairingOptions = {
  /** False when the config file turns access for devices off. */
  enabled: boolean;
  /** The networks a device can use right now, the best one first. */
  networks: Array<PairingNetwork>;
};

export type Permissions = {
  /** End processes. */
  kill: boolean;
  /** Restart services. */
  services: boolean;
  /** Change alert rules, receivers and the quiet hours. */
  alerts: boolean;
  /** Read the log of the system. It can hold passwords. */
  logs: boolean;
  /** Change what is recorded and for how long. */
  settings: boolean;
  /** Let other devices in, with at most its own rights, and remove such devices. */
  invite: boolean;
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
  /**
   * Paths of open files, without sockets and pipes. A device gets at most 1000 of them, and
   * also of the ports and of the connections.
   */
  files: Array<string> | null;
  ports: Array<Port>;
  connections: Array<Connection>;
  /** How many there are, which can be more than `files` has. */
  fileCount: number | null;
  /** How many there are, which can be more than `connections` has. */
  connectionCount: number;
  /** Path of its control group. Only on Linux. */
  group: string | null;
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

/** All processes with the same name, user, service and container, added up. */
export type Program = {
  name: string;
  user: string;
  service: string | null;
  container: string | null;
  processes: number;
  /** Percent of one core. */
  cpu: number;
  memory: number;
  /** Bytes per second. */
  readRate: number;
  writeRate: number;
  downRate: number | null;
  upRate: number | null;
};

/**
 * Programs that started or ended together: those of one container or service, or else
 * processes of one program.
 */
export type ProgramChange = {
  /** Of the first one. For starts and exact ends it is known to the second. */
  time: number;
  change: Change;
  /**
   * The ones that run rarely first, then by start. At most three, or eight for a new
   * container.
   */
  names: Array<string>;
  /** Processes, including those that are not named. */
  count: number;
  service: string | null;
  container: string | null;
  /**
   * Nothing of this container ran in the week before. Only said with a day or more of
   * single processes before the range.
   */
  newContainer: boolean;
  /**
   * For a start: when one like it, of the same program, service and container, ended or
   * was last seen, at most a minute before.
   */
  before: number | null;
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
  /** Why the last message did not arrive. Never holds an address or a token. */
  problem: string | null;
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

/**
 * What is recorded. Only what a device may see and change: remote access, secrets and how much
 * of a command line is kept can only be changed on the machine.
 */
export type Recording = {
  values: RecordingValues;
  /** What `values` would be without changes by a client. */
  before: RecordingValues;
  /**
   * Names of the fields that the config file sets to something else than the default. They
   * can only be changed there.
   */
  inFile: Array<string>;
};

/** Times and sizes are texts such as `14d` and `500MB`, as in the config file. */
export type RecordingValues = {
  history: boolean;
  temperatures: boolean;
  gpus: boolean;
  processes: boolean;
  traffic: boolean;
  services: boolean;
  ports: boolean;
  containers: boolean;
  /** How often CPU, memory, disks, network and sensors are read. */
  everySystem: string;
  /** How often processes, services and ports are read. */
  everyProcesses: string;
  keepRaw: string;
  keepMinute: string;
  keepQuarterHour: string;
  keepEvents: string;
  keepAlerts: string;
  maxSize: string;
  /** Such as `22:00-07:00`, in the time of the machine. */
  quietHours: string | null;
};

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
  | { type: "usageOver"; value: Array<UsageSeries> }
  | { type: "runs"; value: Array<Run> }
  | { type: "logActivity"; value: Array<LogMinute> }
  | { type: "names"; value: Array<HostName> }
  | { type: "recording"; value: Recording }
  | { type: "why"; value: Why }
  | { type: "whyAt"; value: WhyAt }
  | { type: "telemetry"; value: Telemetry }
  | { type: "telemetryReport"; value: string }
  | { type: "pairingOptions"; value: PairingOptions }
  | { type: "pairing"; value: Pairing }
  | { type: "devices"; value: Array<Device> }
  | { type: "processDetails"; value: ProcessDetails }
  | { type: "logs"; value: Array<LogLine> }
  | { type: "denied" }
  | { type: "failed"; value: string };

export type Request =
  | {
      type: "watch";
      needs: Needs;
      /** The only services that are wanted, by name, at most 50. All of them when left out. */
      services?: Array<string>;
    }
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
  | { type: "usageOver"; query: UsageQuery }
  | { type: "runs"; range: TimeRange; app: string; limit: number }
  | { type: "logActivity"; range: TimeRange; service: string | null }
  | { type: "names"; addresses: Array<string> }
  | { type: "alerts" }
  | { type: "alertRules" }
  | { type: "receivers" }
  | { type: "recording" }
  | { type: "why" }
  | { type: "whyAt"; time: number }
  | {
      type: "setRecording";
      /** All values as the client got them. */
      from: RecordingValues;
      values: RecordingValues;
    }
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
  | {
      type: "processDetails";
      pid: number;
      /** Guards against a PID that was given to another process. Devices have to say it. */
      started?: number | null;
    }
  | { type: "logs"; query: LogQuery }
  | { type: "telemetry" }
  | { type: "setTelemetry"; usage?: boolean | null; crashes?: boolean | null }
  | { type: "telemetryReport" }
  | { type: "used"; what: Array<string> }
  | { type: "crashed"; crash: Crash }
  | { type: "testReceiver"; name: string }
  | { type: "pairingOptions" }
  | {
      type: "pair";
      route: Route | null;
      /** Names from `pairingOptions`. They count more than `route`. */
      networks?: Array<string> | null;
      permissions: Permissions;
    }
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

/** One process of a program, from its start to its end. */
export type Run = {
  pid: number;
  /** Unix milliseconds. */
  started: number;
  /** Nothing while it still runs. */
  ended: number | null;
  /** Whether it ended right then. Otherwise it was seen for the last time then, and ended later. */
  exact: boolean;
  cpuMs: number;
  memoryPeak: number;
};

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
  fans: Array<Fan>;
  busiest: Busiest | null;
};

export type Status = {
  version: string;
  hostName: string;
  /** Such as `Arch Linux` or `Windows 11 Pro`. */
  system: string;
  /** Version of the kernel, such as `6.12.63-amd64`, or of Windows, such as `25H2`. */
  kernel: string | null;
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
  /**
   * All addresses of the machine that a device could reach, without ports. Empty from an
   * older agent.
   */
  addresses: Array<string>;
  /** What is missing and why, such as network use per process without permission. */
  problems: Array<string>;
  /**
   * SHA-256 of the certificate that devices recognize this machine by, base64url. Missing
   * when access for devices is off, and from an older agent.
   */
  fingerprint: string | null;
  /**
   * Minutes that the clock on the wall of the machine is ahead of UTC now. The quiet hours
   * follow it. Missing when the machine does not know, and from an older agent.
   */
  utcOffset: number | null;
  /**
   * The version of a newer release, such as `1.2.0`. Missing when there is none, when the
   * agent does not look for one, and from an older agent.
   */
  update: string | null;
};

/** Whether the machine sends usage data and crash reports to the makers of Pocketop. */
export type Telemetry = {
  /** Whether usage data is sent. */
  usage: boolean;
  /** Whether crash reports are sent. */
  crashes: boolean;
  /** Somebody has decided. Otherwise the country does, and a client can ask. */
  chosen: boolean;
  /**
   * Whether nothing is sent before somebody has agreed, because of the country. Missing while
   * the machine does not know its country yet. Nothing is sent then either.
   */
  asks: boolean | null;
  /**
   * `usage` and `crashes`, as far as the config file turns them off. They can only be turned
   * on there. With a mistake in the file, it is both.
   */
  inFile: Array<string>;
  /** When something was sent last, in Unix milliseconds. */
  lastSent: number | null;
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
  fans: Array<Fan> | null;
  busiest: Busiest | null;
};

/** Amounts within one interval, and memory as the average over it. */
export type UsagePoint = {
  /** Start of the interval. Intervals without records are left out. */
  time: number;
  /** Length of the interval that was recorded, in milliseconds. */
  lasting: number;
  cpuMs: number;
  memory: number;
  readBytes: number;
  writtenBytes: number;
  downBytes: number;
  upBytes: number;
};

/** What some programs, services or containers used over time. */
export type UsageQuery = {
  range: TimeRange;
  by: GroupBy;
  /** Each gets its own series. At most ten. */
  names: Array<string>;
  /** Upper limit for the points per series. */
  points: number;
};

export type UsageSeries = { name: string; points: Array<UsagePoint> };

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

/** What the machine does out of the ordinary: the last 10 minutes against the week before. */
export type Why = {
  /** False when nothing was recorded in the last 10 minutes. */
  recorded: boolean;
  /**
   * From how much history the usual comes, in milliseconds. Under an hour, nothing is
   * compared.
   */
  known: number;
  unusual: Array<Finding>;
  /** How the processor and the memory did, as far as that is not unusual. */
  ordinary: Array<Finding>;
};

/**
 * What happened around a moment in the past: five minutes before it and five after. It
 * holds facts that are close in time, and does not say that one caused another. Lines of
 * the log are not part of it, see `logs`.
 */
export type WhyAt = {
  range: TimeRange;
  /**
   * From when on single processes are kept, or nothing without any before the end of
   * `range`. `programs` says nothing about an earlier time. With less than a day of them
   * before `range`, it is not known well which programs rarely run.
   */
  processesSince: number | null;
  /** Times in the range in which nothing was recorded, such as while the machine was off. */
  gaps: Array<TimeRange>;
  /**
   * Oldest first, without ports and paired devices. When the range ends in a gap, the
   * events of the agent that say how the gap ended are last, although they are later.
   */
  events: Array<Event>;
  /** Starts and ends of programs that rarely run, oldest first. */
  programs: Array<ProgramChange>;
  /** The starts and ends that are not in `programs`. Threads of the kernel do not count. */
  leftOut: LeftOut;
  /** The load in the range compared with the week before it, as in `why`. */
  why: Why;
};
```
