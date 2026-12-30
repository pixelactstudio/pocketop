// Everything that `pocketop api` takes and gives. You send `Call` and get `Message`.
// Made from the source of Pocketop. `pocketop face new` writes the one of your version.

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
  /** Mean of the cores that are switched on. Only on Linux, and only read for a screen. */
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
  /** Percent of the time in which the disk had something to do. Only on Linux. */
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
