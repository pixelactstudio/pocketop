// Everything a machine sends is data from somewhere else. What does not have the expected form is
// left out here, so that no screen has to deal with it.
import type {
  Alert,
  AlertRule,
  Battery,
  Busiest,
  Connection,
  Container,
  Cpu,
  Culprit,
  Disk,
  Event,
  Fan,
  Finding,
  Gpu,
  GpuProgram,
  HostName,
  LogLine,
  LogMinute,
  Memory,
  Network,
  Permissions,
  Point,
  Port,
  Process,
  ProcessDetails,
  ProcessesAt,
  ProcessUsage,
  Program,
  ReceiverInfo,
  Recording,
  RecordingValues,
  RuleSettings,
  Run,
  Series,
  Service,
  Status,
  Telemetry,
  Temperature,
  TimeRange,
  UsagePoint,
  UsageSeries,
  UsageTotal,
  Why,
} from '@pocketop/protocol';

import type { Busy, Curve, Miss, Picked, Reading, Space } from './reading.ts';

export type Check<T> = (value: unknown) => value is T;

// 1e999 is valid JSON, and becomes Infinity.
const number: Check<number> = (value): value is number => Number.isFinite(value);
const string: Check<string> = (value): value is string =>
  typeof value === 'string' && value.length <= 65536;
const boolean: Check<boolean> = (value) => typeof value === 'boolean';

/** Longer than any name, path or sentence of an agent, and short enough for Android. */
const LONGEST_NAME = 500;
const LONGEST_SENTENCE = 2000;

/** Half of a character that has two parts. Links cannot hold one. */
const HALF = /[\ud800-\udfff]/gu;

/**
 * Cuts these texts of something that is valid otherwise. A name that is too long must not keep an
 * alert from being told, nor the alerts of other machines.
 */
const cut =
  <T extends object>(check: Check<T>, lengths: Partial<Record<keyof T, number>>): Check<T> =>
  (value): value is T => {
    if (!check(value)) return false;
    const record = value as Record<string, unknown>;
    for (const [key, most] of Object.entries(lengths) as [string, number][]) {
      const text = record[key];
      if (typeof text === 'string') record[key] = text.slice(0, most).replace(HALF, '\ufffd');
    }
    return true;
  };

/** One of a few words. A newer machine may know more of them, so any text passes. */
const word = string as Check<never>;

const optional =
  <T>(check: Check<T>): Check<T | null> =>
  (value): value is T | null =>
    value === null || value === undefined || check(value);

const array =
  <T>(check: Check<T>, max: number): Check<T[]> =>
  (value): value is T[] =>
    Array.isArray(value) && value.length <= max && value.every((item) => check(item));

/** What an older agent does not send becomes null, so that no screen has to ask for `undefined`. */
const object =
  <T extends object>(fields: { [Key in keyof T]-?: Check<T[Key]> }): Check<T> =>
  (value): value is T => {
    if (typeof value !== 'object' || value === null) return false;
    for (const key in fields) {
      const record = value as Record<string, unknown>;
      if (!fields[key](record[key])) return false;
      if (record[key] === undefined) record[key] = null;
    }
    return true;
  };

/** The valid items of a list, or null when it is no list. */
export function list<T>(value: unknown, check: Check<T>, max: number): T[] | null {
  return Array.isArray(value) ? value.slice(0, max).filter(check) : null;
}

/** For names from outside: one short line, without characters that hide or reorder text. */
export function clean(name: string): string {
  return cleanText(name, 64);
}

const HIDDEN = /[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g;

/** The same for a sentence of a machine, which can be longer than a name. */
export function cleanText(text: string, most: number): string {
  return text.replace(HIDDEN, '').trim().slice(0, most);
}

/** The same for a text that keeps its line ends and tabs, such as a line of a log. */
export function cleanLines(text: string): string {
  return text.replace(HIDDEN, (sign) => (sign === '\n' || sign === '\t' ? sign : ''));
}

const load: Check<[number, number, number]> = (value): value is [number, number, number] =>
  Array.isArray(value) && value.length === 3 && value.every(number);

export const isCpu = object<Cpu>({
  model: string,
  usage: number,
  cores: array(number, 4096),
  load: optional(load),
  watts: optional(number),
  clockMhz: optional(number),
  ioWait: optional(number),
  steal: optional(number),
});

export const isMemory = object<Memory>({
  total: number,
  used: number,
  swapTotal: number,
  swapUsed: number,
  cache: optional(number),
  free: optional(number),
});

export const isDisk = object<Disk>({
  mount: string,
  total: number,
  used: number,
  readRate: number,
  writeRate: number,
  busy: optional(number),
  inodesUsedPercent: optional(number),
});

export const isNetwork = object<Network>({
  name: string,
  physical: boolean,
  downRate: number,
  upRate: number,
  downTotal: number,
  upTotal: number,
  // Far more than an interface has, so that one with many does not lose its entry.
  addresses: optional(array(string, 1000)),
});

export const isTemperature = object<Temperature>({
  label: string,
  celsius: number,
  critical: optional(number),
});

export const isBattery = object<Battery>({
  percent: number,
  state: word,
  watts: optional(number),
  secondsLeft: optional(number),
});

export const isGpu = object<Gpu>({
  name: string,
  asleep: boolean,
  usage: optional(number),
  memoryUsed: optional(number),
  memoryTotal: optional(number),
  celsius: optional(number),
  watts: optional(number),
  programs: optional(array(object<GpuProgram>({ name: string, memory: number }), 1000)),
});

export const isFan = object<Fan>({ label: string, rpm: number });

export const isContainer = object<Container>({
  id: string,
  name: string,
  image: string,
  running: boolean,
  status: string,
  cpu: optional(number),
  memory: optional(number),
});

export const isPort = object<Port>({
  protocol: word,
  address: string,
  port: number,
  pid: optional(number),
  process: optional(string),
});

export const isBusiest = object<Busiest>({
  processes: number,
  programs: array(
    object<Program>({
      name: string,
      user: string,
      service: optional(string),
      container: optional(string),
      processes: number,
      cpu: number,
      memory: number,
      readRate: number,
      writeRate: number,
      downRate: optional(number),
      upRate: optional(number),
    }),
    1000,
  ),
});

export const isProcess = object<Process>({
  pid: number,
  parent: optional(number),
  name: string,
  command: string,
  user: string,
  service: optional(string),
  container: optional(string),
  cpu: number,
  memory: number,
  readRate: number,
  writeRate: number,
  downRate: optional(number),
  upRate: optional(number),
  started: number,
});

export const isService = object<Service>({
  name: string,
  description: string,
  state: word,
  pid: optional(number),
  enabled: optional(boolean),
  memory: optional(number),
  restarts: optional(number),
  since: optional(number),
});

export const isAlert = cut(
  object<Alert>({
    rule: string,
    subject: string,
    severity: word,
    message: string,
    since: number,
  }),
  { rule: LONGEST_NAME, subject: LONGEST_NAME, message: LONGEST_SENTENCE },
);

export const isRule = object<AlertRule>({
  settings: object<RuleSettings>({
    name: string,
    when: string,
    severity: word,
    lasting: optional(string),
    cooldown: optional(string),
    except: array(string, 1000),
    notify: optional(array(string, 1000)),
    message: optional(string),
  }),
  source: word,
  on: boolean,
  goesTo: array(string, 1000),
});

export const isReceiver = object<ReceiverInfo>({
  name: string,
  kind: string,
  inFile: boolean,
  problem: optional(string),
});

/** The `subject` of an alert is its rule here, and `about` its thing. */
export const isEvent = cut(
  object<Event>({
    time: number,
    kind: word,
    severity: word,
    subject: string,
    message: string,
    about: optional(string),
  }),
  { subject: LONGEST_NAME, about: LONGEST_NAME, message: LONGEST_SENTENCE },
);

const isPoint = object<Point>({ time: number, average: number, peak: number });

export const isSeries = object<Series>({
  metric: word,
  label: string,
  points: array(isPoint, 10_000),
});

export const isUsage = object<UsageTotal>({
  name: string,
  cpuMs: number,
  memoryAverage: number,
  memoryPeak: number,
  readBytes: number,
  writtenBytes: number,
  downBytes: number,
  upBytes: number,
});

const isUsagePoint = object<UsagePoint>({
  time: number,
  lasting: number,
  cpuMs: number,
  memory: number,
  readBytes: number,
  writtenBytes: number,
  downBytes: number,
  upBytes: number,
});

export const isUsageSeries = object<UsageSeries>({ name: string, points: array(isUsagePoint, 10_000) });

/** An older agent does not send `exact`. */
export const isRun = object<Omit<Run, 'exact'> & { exact: boolean | null }>({
  pid: number,
  started: number,
  ended: optional(number),
  exact: optional(boolean),
  cpuMs: number,
  memoryPeak: number,
});

const parent: Check<[number, string]> = (value): value is [number, string] =>
  Array.isArray(value) && value.length === 2 && number(value[0]) && string(value[1]);

export const isDetails = object<ProcessDetails>({
  program: optional(string),
  directory: optional(string),
  command: string,
  threads: optional(number),
  parents: array(parent, 1000),
  files: optional(array(string, 100_000)),
  fileCount: optional(number),
  group: optional(string),
  ports: array(isPort, 70_000),
  connections: array(
    object<Connection>({ protocol: word, local: string, remote: string, state: string }),
    100_000,
  ),
  connectionCount: number,
});

export const isLogLine = object<LogLine>({
  time: number,
  severity: word,
  source: string,
  message: string,
});

export const isLogMinute = object<LogMinute>({
  time: number,
  lines: number,
  warnings: number,
  errors: number,
});

export const isHostName = object<HostName>({ address: string, name: optional(string) });

const isRecordingValues = object<RecordingValues>({
  history: boolean,
  temperatures: boolean,
  gpus: boolean,
  processes: boolean,
  traffic: boolean,
  services: boolean,
  ports: boolean,
  containers: boolean,
  everySystem: string,
  everyProcesses: string,
  keepRaw: string,
  keepMinute: string,
  keepQuarterHour: string,
  keepEvents: string,
  keepAlerts: string,
  maxSize: string,
  quietHours: optional(string),
});

export const isRecording = object<Recording>({
  values: isRecordingValues,
  before: isRecordingValues,
  inFile: array(string, 100),
});

export const isTelemetry = object<Telemetry>({
  usage: boolean,
  crashes: boolean,
  chosen: boolean,
  asks: optional(boolean),
  inFile: array(string, 100),
  lastSent: optional(number),
});

const isProcessUsage = object<ProcessUsage>({
  pid: number,
  started: number,
  parent: optional(number),
  name: string,
  command: string,
  user: string,
  service: optional(string),
  container: optional(string),
  cpuMs: number,
  memory: number,
  readBytes: number,
  writtenBytes: number,
  downBytes: number,
  upBytes: number,
});

export const isProcessesAt = object<ProcessesAt>({
  range: object<TimeRange>({ from: number, to: number }),
  exact: boolean,
  processes: array(isProcessUsage, 20_000),
});

const isCulprit = object<Culprit>({ name: string, now: string, usual: string });
const isFinding = object<Finding>({
  metric: word,
  says: string,
  usual: string,
  programs: array(isCulprit, 10),
});
export const isWhy = object<Why>({
  recorded: boolean,
  known: number,
  unusual: array(isFinding, 100),
  ordinary: array(isFinding, 100),
});

/** An older agent does not send `addresses`, `utcOffset` or `update`. */
export const isStatus = object<Omit<Status, 'addresses'> & { addresses: string[] | null }>({
  version: string,
  hostName: string,
  system: string,
  kernel: optional(string),
  started: number,
  cpu: number,
  memory: number,
  databaseBytes: number,
  oldest: optional(number),
  clients: number,
  address: optional(string),
  addresses: optional(array(string, 1000)),
  problems: array(string, 100),
  utcOffset: optional(number),
  update: optional(string),
});

/** An older agent does not know all of the permissions. */
type Permitted = { [Right in keyof Permissions]: boolean | null };

export type Welcome = {
  type: 'welcome';
  device: string;
  permissions: Permitted;
  hostName: string;
  /** What the agent understands. Missing in the first versions. */
  level: number | null;
};

export const isWelcome = object<Welcome>({
  type: (value): value is 'welcome' => value === 'welcome',
  // The app shows it as part of commands to copy.
  device: (value): value is string => string(value) && /^[\w-]{1,128}$/.test(value),
  permissions: object<Permitted>({
    kill: boolean,
    services: boolean,
    alerts: optional(boolean),
    logs: optional(boolean),
    settings: optional(boolean),
  }),
  hostName: string,
  level: optional(number),
});

const curve: Check<Curve> = array(
  (value): value is [number, number] => Array.isArray(value) && value.length === 2 && value.every(number),
  1000,
);

export const isMiss = object<Miss>({ count: number, last: number, networks: string });

const isSpace = object<Space>({ mount: string, used: number, total: number });
const isBusy = object<Busy>({ name: string, inside: optional(string), cpu: number, memory: number });

/** What this phone kept of a machine. */
export const isReading = object<Reading>({
  time: number,
  dayRead: optional(number),
  system: optional(string),
  kernel: optional(string),
  cpu: optional(number),
  peak: optional(number),
  memory: optional(object<NonNullable<Reading['memory']>>({ used: number, total: number })),
  disk: optional(isSpace),
  otherDisks: optional(array(isSpace, 10)),
  network: optional(object<NonNullable<Reading['network']>>({ down: number, up: number })),
  disks: optional(object<NonNullable<Reading['disks']>>({ read: number, written: number })),
  battery: optional(isBattery),
  day: object<Reading['day']>({
    cpu: curve,
    memory: curve,
    disk: curve,
    down: curve,
    up: curve,
    read: curve,
    written: curve,
    battery: curve,
    heat: optional(curve),
    power: optional(curve),
  }),
  programs: optional(
    array(object<NonNullable<Reading['programs']>[number]>({ name: string, parts: array(number, 1000) }), 10),
  ),
  heat: optional(object<NonNullable<Reading['heat']>>({ now: optional(number), peak: optional(number) })),
  power: optional(object<NonNullable<Reading['power']>>({ now: optional(number), peak: optional(number), tooOld: boolean })),
  busiest: optional(object<NonNullable<Reading['busiest']>>({ cpu: array(isBusy, 20), memory: array(isBusy, 20) })),
  picked: optional(array(object<Picked>({ pick: string, state: word, since: optional(number), image: optional(string) }), 100)),
});
