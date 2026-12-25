---
title: Data and requests
description: Everything that pocketop api takes and gives, for frontends and scripts
---

`pocketop api` is the way to all data and actions of Pocketop, for [frontends](frontends.md) and for
scripts. One JSON text per line, in both directions:

```text
→ {"id":1,"request":{"type":"status"}}
← {"type":"reply","id":1,"reply":{"type":"status","value":{"version":"0.2.0", …}}}
```

- Every request has an `id`: a whole number from 0 to 4294967295 that you choose, such as 1, 2, 3 and
  so on. The reply has the same one. Replies can come in another order than the requests.
- Every request gets exactly one reply. When something went wrong, it is
  `{"type":"failed","value":"why"}`. A line that cannot be read gets that too, with the `id` 0 if it has
  none.
- It ends when its input ends, after the last reply and the first numbers of a `watch`.
- Settings that are `null` in the types below can be left out of a request.

Times are Unix milliseconds, sizes are bytes and rates are bytes per second, unless the types say
something else. What the numbers mean exactly is in [Calculations](calculations.md).

## Live numbers

| Request | |
|---|---|
| `watch` | `needs` names what you want: `cpu`, `memory`, `disks`, `networks`, `temperatures`, `batteries`, `gpus`, `processes`, `services`, `containers`, `ports`, `fans`, `busiest`. What is missing counts as `false`. Each `watch` replaces the one before, and one with nothing in it stops the numbers |

After the reply, `update` messages arrive, about one per second. The first one has everything you
asked for, and `null` in it means that there is none, such as no battery. After that, a part is `null`
when it did not change, so keep the last one. A part that
did change is complete, except for processes:

```json
{ "type": "update", "update": { "time": 1767225600000, "cpu": null, "processes": { "changed": [ … ], "gone": [4711] }, … } }
```

`changed` has new and changed processes, and `gone` has the PIDs that no longer exist. Keep them in a
map by `pid`. A new `watch` starts from nothing again, so empty what you kept.

`busiest` is for a screen that does not list all processes: the six programs that use the most CPU,
memory, disk and network, each of them once. It needs the agent, and stays `null` without it.

The agent mostly has no access to Docker, so the names of containers come from your own rights. A
process then has the short ID in `container`, and so do totals by container: look it up as `id` in
`containers`.

## Messages that come by themselves

| Message | When |
|---|---|
| `update` | After `watch`, as above |
| `alerts` | All alerts that are firing, once at the start and when they change. Needs the agent |
| `source` | At the start, and when the agent comes or goes. `agent` is `false` without one, and `problem` says why when it is there but does not work |

Without the agent, the first update has no real rates yet, because those need two readings. The next
one follows quickly. Live numbers and the requests of [Look closer](#look-closer) and
[Actions](#actions) work. The others fail, network use per process is `null`, and `alerts` from before
no longer count.

## The past

These need the agent.

| Request | Answer |
|---|---|
| `history` | Values of `metrics` over a `range`, as averages and peaks. `points` is the most you want per line, such as the width of your graph |
| `processesAt` | What ran at one moment, and what it used around then |
| `usage` | What was used in a `range`, added up `by` app, user, service, container or remote address. `app` limits it to one program |
| `usageOver` | The same for up to ten `names` of apps, services or containers, in steps over the `range`, such as for a graph |
| `runs` | Every process of the program `app` in a `range`: when it ran and what it used. The one that started last comes first, at most `limit` |
| `events` | What happened: services, containers, ports, alerts, devices. Newest first, at most `limit`. Empty `kinds` means all |
| `status` | The agent itself: version, machine with its kernel and addresses, what it uses, since when it has records, and what is missing |

```json
{ "id": 2, "request": { "type": "history", "query": {
  "range": { "from": 1767139200000, "to": 1767225600000 },
  "points": 120,
  "metrics": ["cpu.used_percent", "memory.used_percent"]
} } }
```

A metric with several things to measure, such as disks, has one series for each, with its name in
`label`.

## Look closer

| Request | Answer |
|---|---|
| `processDetails` | Path, folder, threads, parents, open files, ports, connections and control group of the process `pid`. With `started`, it fails when another process has that `pid` by now |
| `logs` | The journal or the event log, oldest first: the newest `limit` lines, of one `service`, or between the times `after` and `before`. `severity` leaves out what is less severe, and `search` what does not have this text |
| `logActivity` | How many lines there are per minute in a `range`, and how many of them are warnings and errors. `service` limits it to one |
| `names` | The names of up to 50 `addresses`, such as those of connections. One that is not found within 2 seconds is `null` |

They show what you may see with your own rights. For more, start `sudo pocketop`. The log gets 60
seconds. After that, `logs` has the newest lines that were found until then, and `logActivity` fails.

## Actions

| Request | Does |
|---|---|
| `kill` | Asks a process to end |
| `forceKill` | Ends it at once. It cannot save anything |
| `restartService` | Restarts the service `name`, and answers when it runs again |

They use your own rights, never those of the agent. Nobody asks again, so ask in your frontend.
`started` comes from the process. It makes sure that you do not hit another process that got the
same `pid`.

## Alerts

These need the agent. [Alerts](alerts.md) explains rules, conditions and receivers.

| Request | Does |
|---|---|
| `alerts` | All that are firing. The message `alerts` brings them without asking |
| `alertRules`, `receivers` | Lists them. Addresses and tokens of receivers are never shown |
| `setRule` | Makes a rule, or changes the one that was called `before` |
| `switchRule` | Turns a rule on or off |
| `removeRule` | Removes a rule, or brings back the original of a changed preset |
| `setReceiver` | Adds a receiver. With `replace`, it can take the place of one with that name |
| `removeReceiver` | Removes it |
| `testReceiver` | Sends a test message, and answers when it arrived or failed |

## What is recorded

These need the agent. [Configuration](configuration.md) explains the values.

| Request | Does |
|---|---|
| `recording` | Shows what is recorded, how often and for how long, and what can only be changed in the config file |
| `setRecording` | Changes it from `from`, which are all values as you got them, to `values`. Fails when somebody else has changed them since: then ask for `recording` again |

A shorter time or a smaller size deletes older history for good, so ask first. It needs an
administrator, unless only `quietHours` changes. Otherwise the reply is `denied`.

## Paired devices

`pair`, `devices`, `setPermissions` and `revoke` do what the [commands](commands.md#paired-devices) of the
same kind do. They need the agent, and giving a right needs an administrator. Otherwise the reply is
`denied`.

## Versions

New requests, messages and fields can come at any time, so ignore what you do not know. When
something existing changes or goes away, the version goes up. It is `1` now. A frontend says in
`frontend.toml` which one it was made for, and Pocketop refuses to open one that does not fit.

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

/** The programs that use the most of anything, each one once. */
export type Busiest = {
  /** All processes of the machine. */
  processes: number;
  programs: Array<Program>;
};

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
  /** What the processor draws, where it says so. */
  watts: number | null;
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
  /**
   * For an alert: which disk, sensor, process or service. The rule is in `subject`. Missing
   * for alerts that were recorded before this was kept.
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
  | "action";

export type Fan = {
  label: string;
  /** Turns per minute. */
  rpm: number;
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
  | "cpu.watts"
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
  | "fan.rpm"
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
  /** Change alert rules, receivers and the quiet hours. */
  alerts: boolean;
  /** Read the log of the system. It can hold passwords. */
  logs: boolean;
  /** Change what is recorded and for how long. */
  settings: boolean;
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
  | { type: "usageOver"; query: UsageQuery }
  | { type: "runs"; range: TimeRange; app: string; limit: number }
  | { type: "logActivity"; range: TimeRange; service: string | null }
  | { type: "names"; addresses: Array<string> }
  | { type: "alerts" }
  | { type: "alertRules" }
  | { type: "receivers" }
  | { type: "recording" }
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

/** One process of a program, from its start to its end. */
export type Run = {
  pid: number;
  /** Unix milliseconds. */
  started: number;
  /** Nothing while it still runs. */
  ended: number | null;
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
   * Minutes that the clock on the wall of the machine is ahead of UTC now. The quiet hours
   * follow it. Missing when the machine does not know, and from an older agent.
   */
  utcOffset: number | null;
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
```
