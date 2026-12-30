// The state machine for one machine: connect, prove who we are, stay connected, ask for things.
import type {
  Alert,
  AlertRule,
  Device,
  Event,
  EventKind,
  GroupBy,
  HistoryQuery,
  HostName,
  LogLine,
  LogMinute,
  LogQuery,
  Metric,
  Needs,
  Permissions,
  ProcessDetails,
  ProcessesAt,
  ReceiverInfo,
  Recording,
  RecordingValues,
  Request,
  Series,
  Service,
  Status as AgentStatus,
  Telemetry,
  TimeRange,
  Update,
  UsageQuery,
  UsageSeries,
  UsageTotal,
  Why,
} from '@pocketop/protocol';

import {
  cleanText,
  clean,
  cleanLines,
  isAlert,
  isDevice,
  isDetails,
  isEvent,
  isHostName,
  isLogLine,
  isLogMinute,
  isPairing,
  isProcessesAt,
  isReceiver,
  isRecording,
  isRule,
  isRun,
  isSeries,
  isStatus,
  isTelemetry,
  isUsage,
  isUsageSeries,
  isWhy,
  isWelcome,
  list,
  type Welcome,
} from './check.ts';
import { type PairingLink, parsePairingLink, splitHost } from './link.ts';
import {
  apply,
  type Live,
  type Moment,
  NO_NEEDS,
  NOTHING,
  remember,
  sample,
  type Sample,
  told,
  TREND_MS,
} from './live.ts';
import { explain, isFinal } from './reasons.ts';
import type { Socket, Transport } from './transport.ts';

const HANDSHAKE_MS = 15_000;
const REPLY_MS = 20_000;
/** For the first update, which an agent sends right away. */
const CLOCK_MS = 5_000;
/** The agent gives a receiver 30 seconds to take a test message. */
const TEST_MS = 40_000;
/** The agent hangs up when a message is larger. */
const LONGEST_CALL = 64 * 1024;
const LONGEST_PAUSE_MS = 30_000;
/** The agent blocks an address for a minute after too many attempts. */
const LIMIT_PAUSE_MS = 65_000;

/** An older agent hangs up when it gets a request that it does not know. */
const NOT_FOR_OLD: Request['type'][] = [
  'alertRules',
  'receivers',
  'setRule',
  'removeRule',
  'switchRule',
  'setReceiver',
  'removeReceiver',
  'testReceiver',
];

/** What came with a later level. Asking for it below that level ends the connection. */
const SINCE: { requests: Partial<Record<Request['type'], number>>; metrics: Partial<Record<Metric, number>> } = {
  requests: {
    logs: 2,
    logActivity: 2,
    processDetails: 2,
    usageOver: 2,
    runs: 2,
    names: 2,
    recording: 2,
    setRecording: 2,
    telemetry: 3,
    setTelemetry: 3,
    why: 5,
    pair: 9,
    devices: 9,
    revoke: 9,
  },
  metrics: {
    'cpu.watts': 2,
    'fan.rpm': 2,
    'disk.busy_percent': 3,
    'disk.inodes_used_percent': 3,
    'battery.health_percent': 7,
    'battery.cycles': 7,
    'disk.failing': 8,
    'disk.wear_percent': 8,
  },
};
const NEEDS_SINCE: Partial<Record<keyof Needs, number>> = { fans: 2, busiest: 2 };
/** The agent asks its resolver for no more at once. */
const MOST_NAMES = 50;
/** Addresses of one machine. */
const MOST_HOSTS = 8;
/** The agent refuses a `watch` that names more services. */
const MOST_SERVICES = 50;

/**
 * A request as text. All numbers that the agent takes are whole, and it hangs up when it gets
 * another one. Times that a screen has worked out can have a fraction, so they are rounded here.
 */
function written(call: { id: number; request: Request }): string {
  return JSON.stringify(call, (_, value: unknown) => {
    if (typeof value !== 'number') return value;
    const whole = Math.round(value);
    if (!Number.isSafeInteger(whole)) throw new Error('The machine does not know such a time or number.');
    return whole;
  });
}

/** What a screen can only show when the agent is new enough. */
export type Feature =
  | 'rules'
  | 'logs'
  | 'details'
  | 'usageOver'
  | 'runs'
  | 'names'
  | 'recording'
  | 'fans'
  | 'processorWatts'
  | 'telemetry';

const FEATURES: Record<Exclude<Feature, 'rules'>, number> = {
  logs: 2,
  details: 2,
  usageOver: 2,
  runs: 2,
  names: 2,
  recording: 2,
  fans: 2,
  processorWatts: 2,
  telemetry: 3,
};

function tooOldFor(level: number, old: boolean): Feature[] {
  const names = Object.keys(FEATURES) as (keyof typeof FEATURES)[];
  return [...(old ? ['rules' as const] : []), ...names.filter((name) => level < FEATURES[name])];
}

export type Action = Extract<
  Request,
  {
    type:
      | 'kill'
      | 'restartService'
      | 'setRule'
      | 'removeRule'
      | 'switchRule'
      | 'setReceiver'
      | 'removeReceiver'
      | 'testReceiver'
      | 'setRecording'
      | 'setTelemetry'
      | 'revoke';
  }
>;

/** What a screen or a widget needs. With `only`, no other services than these. */
export type Watching = Partial<Needs> & { only?: string[] };

export type Status = 'off' | 'connecting' | 'online' | 'offline' | 'refused';

/** `reason` as in `explain`. */
export type Tried = { host: string; reason: string };

/**
 * What the server needs to know before it lets us in, such as a password of SSH. `confirm` is yes or
 * no, `text` shows what is typed. Answer once: null gives up.
 */
export type Question = { kind: 'password' | 'confirm' | 'text'; prompt: string; answer(text: string | null): void };

export type State = {
  status: Status;
  /** Why it is offline or refused, as a sentence. */
  problem: string | null;
  /** The addresses of the last round that led nowhere, and what each of them said. */
  tried: Tried[];
  /** Waits for an answer, and until then nothing happens. */
  ask: Question | null;
  /** One line that SSH said about the last failure. */
  detail: string | null;
  /** The ID of the machine that this one turned out to be, after `moved`. */
  moved: string | null;
  /** When it tries again by itself. Null while it does not wait for that. */
  next: number | null;
  hostName: string;
  /** The ID that the machine knows this device by, for the commands that name it. */
  device: string;
  permissions: Permissions;
  /** The agent is from before alert rules and receivers could be changed from here. */
  old: boolean;
  /** What the agent understands. Stays while the connection is lost. */
  level: number;
  /** What the agent is too old for. */
  tooOldFor: Feature[];
  /** The one of its addresses that leads to the machine, as `host:port`. */
  host: string | null;
  /** Where the machine says that it can be reached, for the next time. Empty when it does not say. */
  hosts: string[];
  /** What `pocketop web` reaches it by: `host:port`, or where SSH goes when `device` is `ssh`. */
  via: string | null;
  /** Goes up when this app may have changed rules or receivers, so that lists are asked for again. */
  edits: number;
  live: Live;
  trend: Sample[];
  /** How far the clock of the machine was ahead of this phone at its last update, in milliseconds. */
  ahead: number | null;
  /** The last minute, for `curve`. */
  recent: Moment[];
  alerts: Alert[];
  /** False while `pocketop web` reads its computer without an agent: then nothing fires and nothing is recorded. */
  agent: boolean;
};

export type Address = { hosts: string[]; fingerprint: string; key: string; device: string };

/** Not an answer from the machine. Asking again makes sense once it is online. */
export class Disconnected extends Error {}

/** The words of the machine, which can name its processes. They never go into a crash report. */
export class MachineSaid extends Error {
  override name = 'MachineSaid';
}

/** Somebody else was faster. The screen has to load the values again before it can change them. */
export class Outdated extends Error {}

type Pending = { resolve(value: unknown): void; reject(error: Error): void; timer: Timer };
type Timer = ReturnType<typeof setTimeout>;

/** One attempt to get past the handshake. Ends in exactly one of the two callbacks. */
function handshake(
  transport: Transport,
  target: Parameters<Transport>[0],
  on: {
    welcome(welcome: Welcome): void;
    /** `denied` is what the refusal said besides its reason. */
    failed(reason: string, denied?: Record<string, unknown> | null): void;
    message(text: string): void;
    closed(reason: string): void;
    /** Without it, a question ends the attempt. */
    ask?(question: Question): void;
  },
  patience = HANDSHAKE_MS,
): Socket {
  let welcomed = false;
  let isOver = false;
  const fail = (reason: string, denied?: Record<string, unknown> | null) => {
    isOver = true;
    clearTimeout(timer);
    socket.close();
    if (welcomed) on.closed(reason);
    else on.failed(reason, denied);
  };
  const socket = transport(target, {
    message(text) {
      if (welcomed) return on.message(text);
      const message = parse(text);
      if (isWelcome(message)) {
        welcomed = true;
        clearTimeout(timer);
        on.welcome(message);
      } else if (message?.type === 'ask' && on.ask && isAsked(message)) {
        // The user may take longer than a machine gets to answer.
        clearTimeout(timer);
        const { id, kind, prompt } = message;
        let isAnswered = false;
        on.ask({
          kind,
          prompt: cleanLines(prompt).slice(0, 2000),
          answer(text) {
            if (isAnswered || isOver) return;
            isAnswered = true;
            timer = wait();
            socket.send(JSON.stringify({ type: 'answer', id, text }));
          },
        });
      } else {
        const reason = message?.type === 'denied' && message.reason;
        fail(typeof reason === 'string' ? reason : 'protocol', message);
      }
    },
    closed: fail,
  });
  const wait = () => setTimeout(() => fail('network'), patience);
  let timer = wait();
  return {
    send: socket.send,
    close() {
      isOver = true;
      clearTimeout(timer);
      socket.close();
    },
  };
}

function isAsked(message: Record<string, unknown>): message is { id: number; kind: Question['kind']; prompt: string } {
  const { id, kind, prompt } = message;
  return Number.isSafeInteger(id) && typeof prompt === 'string' && (kind === 'password' || kind === 'confirm' || kind === 'text');
}

function parse(text: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === 'object' ? (value as Record<string, unknown> | null) : null;
  } catch {
    return null;
  }
}

/** Uses up the code of a link. Resolves with the ID that the machine gave this device. */
export function pair(transport: Transport, link: PairingLink, key: string): Promise<Welcome> {
  return new Promise((resolve, reject) => {
    const attempt = (index: number, before: string | null) => {
      const host = link.hosts[index];
      if (!host) return reject(new Error(explain(before ?? 'network')));
      const socket = handshake(
        transport,
        { host, fingerprint: link.fingerprint, key, code: link.code },
        {
          welcome(welcome) {
            socket.close();
            resolve(welcome);
          },
          failed(reason) {
            // Another address may lead to the machine. But it is the same machine that says no.
            if (reason === 'network' || reason === 'certificate') {
              attempt(index + 1, reason === 'network' ? before : reason);
            } else {
              reject(new Error(explain(reason)));
            }
          },
          message() {},
          closed() {},
        },
      );
    };
    attempt(0, null);
  });
}

export class Connection {
  state: State = {
    status: 'off',
    problem: null,
    tried: [],
    ask: null,
    detail: null,
    moved: null,
    next: null,
    hostName: '',
    device: '',
    permissions: { kill: false, services: false, alerts: false, logs: false, settings: false, invite: false },
    old: false,
    level: 1,
    tooOldFor: [],
    host: null,
    hosts: [],
    via: null,
    edits: 0,
    live: NOTHING,
    trend: [],
    ahead: null,
    recent: [],
    alerts: [],
    agent: true,
  };

  /** Told what was done on the machine, after it worked. */
  acted: ((type: Action['type']) => void) | null = null;

  /**
   * Counted since this was made: characters, which are bytes but for a few names, how often it
   * connected again after it was lost, and since when. Not in the state, as nothing has to render again with them.
   */
  readonly used = { received: 0, sent: 0, again: 0, since: 0 };

  readonly #transport: Transport;
  #address: Address;
  readonly #patience: number;
  readonly #device: string;
  readonly #listeners = new Set<() => void>();
  readonly #watchers = new Set<Watching>();
  readonly #pending = new Map<number, Pending>();
  #socket: Socket | null = null;
  #retry: Timer | undefined;
  #lastId = 0;
  /** Which address to try next. Stays at one that worked. */
  #host = 0;
  /** Rounds through all addresses that did not lead to a lasting connection. */
  #rounds = 0;
  /** When the current connection was established. */
  #since = 0;
  /** The last connection ended by itself, and not because the app left the screen. */
  #broke = false;
  /** A reason that says more than "no answer", from any address of this round. */
  #reason: string | null = null;
  #tried: Tried[] = [];
  #watched = NO_NEEDS;
  /** The only services that the last `watch` with services named. Empty when it asked for all. */
  #named: string[] = [];
  /**
   * The answer to those names. Apart from `state.live`, where screens would take it for the whole
   * list, so only the moments in `state.recent` have it.
   */
  #some: Service[] = NOTHING.services;
  /** The `watch` that changed the names, while it has no reply. Until then, updates are older. */
  #renamed = 0;

  /**
   * `patience` is how long one address gets to answer, in milliseconds. `device` is what the user
   * holds, for the words of a refusal.
   */
  constructor(transport: Transport, address: Address, patience = HANDSHAKE_MS, device = 'phone') {
    this.#device = device;
    this.#transport = (target, listener) => {
      const socket = transport(target, {
        closed: listener.closed,
        message: (text) => {
          this.used.received += text.length;
          listener.message(text);
        },
      });
      return {
        close: socket.close,
        send: (text) => {
          this.used.sent += text.length;
          socket.send(text);
        },
      };
    };
    this.#address = address;
    this.#patience = patience;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  getState = (): State => this.state;

  /** Also skips the pause before the next attempt. */
  start(): void {
    if (this.#socket) return;
    clearTimeout(this.#retry);
    this.#rounds = 0;
    this.#set({ status: 'connecting', next: null });
    this.#open(0);
  }

  stop(): void {
    clearTimeout(this.#retry);
    this.#socket?.close();
    this.#lost();
    this.#set({ status: 'off', problem: null, next: null, ask: null, detail: null, moved: null });
  }

  /** Streams these metrics until the returned function is called. */
  watch(needs: Watching): () => void {
    // Two pages may pass the same object, and each stops for itself.
    const own = { ...needs };
    this.#watchers.add(own);
    this.#scheduleWatch();
    return () => {
      this.#watchers.delete(own);
      this.#scheduleWatch();
    };
  }

  /** What the clock of the machine shows now. Without an update within 5 seconds, that of this phone. */
  async time(): Promise<number> {
    if (this.state.ahead === null && this.state.status === 'online') {
      const unwatch = this.watch({ memory: true });
      await new Promise<void>((resolve) => {
        const finish = () => {
          clearTimeout(timer);
          stop();
          resolve();
        };
        const timer = setTimeout(finish, CLOCK_MS);
        const stop = this.subscribe(() => {
          if (this.state.ahead !== null || this.state.status !== 'online') finish();
        });
      });
      unwatch();
    }
    return Date.now() + (this.state.ahead ?? 0);
  }

  /** Leaves out what an older agent does not record. */
  async history(query: HistoryQuery): Promise<Series[]> {
    const metrics = query.metrics.filter((metric) => (SINCE.metrics[metric] ?? 1) <= this.state.level);
    if (metrics.length === 0 && query.metrics.length > 0) return [];
    if (metrics.length < query.metrics.length) query = { ...query, metrics };
    return list(await this.#ask({ type: 'history', query }, 'history'), isSeries, 1000) ?? [];
  }

  /** What each app used, or with `app`, each address that it talked to. */
  async usage(range: TimeRange, app: string | null = null): Promise<UsageTotal[]> {
    const request: Request = { type: 'usage', range, by: app === null ? 'app' : 'remote', app };
    return list(await this.#ask(request, 'usage'), isUsage, 5000) ?? [];
  }

  /** What each user, service, container and so on used. */
  async usageBy(range: TimeRange, by: GroupBy): Promise<UsageTotal[]> {
    return list(await this.#ask({ type: 'usage', range, by, app: null }, 'usage'), isUsage, 5000) ?? [];
  }

  /** What up to ten apps, services or containers used, in steps. */
  async usageOver(query: UsageQuery): Promise<UsageSeries[]> {
    return list(await this.#ask({ type: 'usageOver', query }, 'usageOver'), isUsageSeries, 10) ?? [];
  }

  /** The processes of an app, the one that started last first. */
  async runs(range: TimeRange, app: string, limit: number) {
    return list(await this.#ask({ type: 'runs', range, app, limit }, 'runs'), isRun, limit) ?? [];
  }

  /** A close look at one process. `started` is that of the process, in seconds. */
  async details(pid: number, started: number): Promise<ProcessDetails> {
    const value = await this.#ask({ type: 'processDetails', pid, started }, 'processDetails');
    if (!isDetails(value)) throw new Error(explain('protocol'));
    return value;
  }

  /** The newest lines that fit, oldest first. Needs the right `logs`. */
  async logs(query: Partial<LogQuery> & { limit: number }): Promise<LogLine[]> {
    const all: LogQuery = {
      service: null,
      severity: null,
      search: null,
      after: null,
      before: null,
      ...query,
    };
    const lines = list(await this.#ask({ type: 'logs', query: all }, 'logs'), isLogLine, query.limit) ?? [];
    return lines.map((line) => ({ ...line, message: cleanLines(line.message) }));
  }

  /** Lines per minute. Minutes without any are left out. Needs the right `logs`. */
  async logActivity(range: TimeRange, service: string | null = null): Promise<LogMinute[]> {
    const request: Request = { type: 'logActivity', range, service };
    return list(await this.#ask(request, 'logActivity'), isLogMinute, 50_000) ?? [];
  }

  /**
   * The names of addresses, as the machine finds them. Those without one are left out, and so is
   * what is no address, such as the row `other`.
   */
  async names(addresses: string[]): Promise<Map<string, string>> {
    const found = new Map<string, string>();
    const all = [...new Set(addresses)].filter((address) => /^[\da-f:.]*[:.][\da-f:.]*$/i.test(address));
    for (let start = 0; start < all.length; start += MOST_NAMES) {
      const some = all.slice(start, start + MOST_NAMES);
      const value = await this.#ask({ type: 'names', addresses: some }, 'names');
      for (const { address, name } of list<HostName>(value, isHostName, MOST_NAMES) ?? []) {
        const shown = name && clean(name);
        if (shown) found.set(address, shown);
      }
    }
    return found;
  }

  async recording(): Promise<Recording> {
    const value = await this.#ask({ type: 'recording' }, 'recording');
    if (!isRecording(value)) throw new Error(explain('protocol'));
    return value;
  }

  /**
   * Deletes history when a time gets shorter: see `shortened`. Needs the right `settings`, and for
   * the quiet hours `alerts`. `from` are the values as they were loaded. Fails with `Outdated` when
   * they do not count any more.
   */
  async setRecording(from: RecordingValues, values: RecordingValues): Promise<void> {
    try {
      await this.act({ type: 'setRecording', from, values });
    } catch (error) {
      if (!(error instanceof Error) || !error.message.includes('changed meanwhile')) throw error;
      throw new Outdated('Somebody else changed these settings a moment ago. Look at the new values and try again.');
    }
  }

  async processesAt(time: number): Promise<ProcessesAt> {
    const value = await this.#ask({ type: 'processesAt', time }, 'processesAt');
    if (!isProcessesAt(value)) throw new Error(explain('protocol'));
    return value;
  }

  /** The newest first. All kinds when none is named. */
  async events(range: TimeRange, limit: number, kinds: EventKind[] = []): Promise<Event[]> {
    const request: Request = { type: 'events', range, kinds, limit };
    return list(await this.#ask(request, 'events'), isEvent, limit) ?? [];
  }

  /** What fires now. The state has it too, but does not say whether it has arrived yet. */
  async firing(): Promise<Alert[]> {
    const alerts = list(await this.#ask({ type: 'alerts' }, 'alerts'), isAlert, 1000);
    // Not an empty list, which would mean that everything is over.
    if (!alerts) throw new Error(explain('protocol'));
    return alerts;
  }

  async status(): Promise<AgentStatus> {
    const value = await this.#ask({ type: 'status' }, 'status');
    if (!isStatus(value)) throw new Error(explain('protocol'));
    return { ...value, addresses: value.addresses ?? [] };
  }

  /** What is out of the ordinary, against the week before. From level 5 on. */
  async why(): Promise<Why> {
    const value = await this.#ask({ type: 'why' }, 'why');
    if (!isWhy(value)) throw new Error(explain('protocol'));
    return value;
  }

  /** Whether the machine sends usage data and crash reports. */
  async telemetry(): Promise<Telemetry> {
    const value = await this.#ask({ type: 'telemetry' }, 'telemetry');
    if (!isTelemetry(value)) throw new Error(explain('protocol'));
    return value;
  }

  /** Those that are paired, and those that are here without pairing. Needs the right `invite`. */
  async devices(): Promise<Device[]> {
    const devices = list(await this.#ask({ type: 'devices' }, 'devices'), isDevice, 1000);
    // Not an empty list, which would mean that nobody else gets in.
    if (!devices) throw new Error(explain('protocol'));
    return devices.map((device) => ({ ...device, name: clean(device.name), person: device.person && clean(device.person) }));
  }

  /** A code that lets one more device in, with at most the rights of this one. Needs the right `invite`. */
  async invite(permissions: Permissions): Promise<PairingLink> {
    const value = await this.#ask({ type: 'pair', route: null, networks: null, permissions }, 'pairing');
    const link = isPairing(value) ? parsePairingLink(value.link) : '';
    if (typeof link === 'string') throw new Error(explain('protocol'));
    return link;
  }

  async rules(): Promise<AlertRule[]> {
    return list(await this.#ask({ type: 'alertRules' }, 'alertRules'), isRule, 1000) ?? [];
  }

  async receivers(): Promise<ReceiverInfo[]> {
    return list(await this.#ask({ type: 'receivers' }, 'receivers'), isReceiver, 1000) ?? [];
  }

  /** Does something on the machine, or fails with the reason. */
  async act(request: Action): Promise<void> {
    if (request.type === 'testReceiver') {
      await this.#ask(request, 'done', TEST_MS);
      return this.acted?.(request.type);
    }
    try {
      await this.#ask(request, 'done');
      this.acted?.(request.type);
    } finally {
      // Also after an error: the answer can get lost when the change is already made.
      if (NOT_FOR_OLD.includes(request.type)) this.#set({ edits: this.state.edits + 1 });
    }
  }

  #set(change: Partial<State>): void {
    this.state = { ...this.state, ...change };
    for (const listener of this.#listeners) listener();
  }

  /** `tried` counts the addresses of this round. */
  #open(tried: number): void {
    const { hosts, fingerprint, key, device } = this.#address;
    if (tried === 0) {
      this.#reason = null;
      this.#tried = [];
    }
    const host = hosts[this.#host % hosts.length]!;
    this.#socket = handshake(
      this.#transport,
      { host, fingerprint, key, device },
      {
        welcome: (welcome) => this.#welcome(welcome, host),
        failed: (reason, denied) => {
          this.#socket = null;
          this.#tried.push({ host, reason });
          const { detail, machine } = denied ?? {};
          this.#set({
            ask: null,
            detail: (typeof detail === 'string' && cleanText(detail, 200)) || null,
            moved: reason === 'moved' && typeof machine === 'string' && /^[\w-]{1,128}$/.test(machine) ? machine : null,
          });
          this.#failed(reason, tried + 1);
        },
        ask: ({ kind, prompt, answer }) =>
          this.#set({
            status: 'connecting',
            next: null,
            ask: {
              kind,
              prompt,
              answer: (text) => {
                this.#set({ ask: null });
                answer(text);
              },
            },
          }),
        message: (text) => this.#message(text),
        closed: (reason) => {
          this.#lost();
          this.#tried = [];
          // It sends what it must not, and would do so again.
          if (reason === 'protocol') return this.#set({ status: 'refused', problem: explain(reason) });
          this.#broke = true;
          // One that keeps breaking right away gets longer and longer pauses.
          if (Date.now() - this.#since > LONGEST_PAUSE_MS) this.#rounds = 0;
          this.#later('connecting', null);
        },
      },
      this.#patience,
    );
  }

  #failed(reason: string, tried: number): void {
    if (isFinal(reason)) return this.#set({ status: 'refused', problem: explain(reason), tried: this.#tried, next: null });
    if (reason === 'limit') return this.#later('offline', explain(reason), LIMIT_PAUSE_MS);
    if (reason !== 'network') this.#reason = reason;
    this.#host++;
    if (tried < this.#address.hosts.length) return this.#open(tried);
    this.#later('offline', explain(this.#reason ?? reason));
  }

  #later(
    status: 'offline' | 'connecting',
    problem: string | null,
    pause = Math.min(LONGEST_PAUSE_MS, 1000 * 2 ** this.#rounds),
  ): void {
    this.#rounds++;
    this.#set({ status, problem, tried: this.#tried, next: Date.now() + pause });
    this.#retry = setTimeout(() => this.#open(0), pause);
  }

  #welcome({ device, permissions, hostName, level, hosts: said, via }: Welcome, host: string): void {
    this.#since = Date.now();
    if (this.#broke) this.used.again++;
    this.#broke = false;
    this.used.since = this.#since;
    this.#watched = NO_NEEDS;
    this.#named = [];
    this.#renamed = 0;
    const { kill, services, alerts, logs, settings, invite } = permissions;
    const valid = (said ?? []).filter((one) => splitHost(one));
    // The one that has just worked stays, also when the machine does not know of it.
    const hosts = valid.length > 0 ? [...new Set([host, ...valid])].slice(0, MOST_HOSTS) : [];
    if (hosts.length > 0) {
      this.#address = { ...this.#address, hosts };
      this.#host = 0;
    }
    const old = alerts === null;
    this.#set({
      status: 'online',
      problem: null,
      tried: [],
      ask: null,
      detail: null,
      moved: null,
      next: null,
      permissions: {
        kill: kill ?? false,
        services: services ?? false,
        alerts: alerts ?? false,
        logs: logs ?? false,
        settings: settings ?? false,
        invite: invite ?? false,
      },
      old,
      level: level ?? 1,
      tooOldFor: tooOldFor(level ?? 1, old),
      host,
      hosts,
      via: via ?? null,
      hostName,
      device,
      agent: true,
      trend: [],
      ahead: null,
      recent: [],
    });
    this.#updateWatch();
    this.#ask({ type: 'alerts' }, 'alerts').then(
      (alerts) => this.#alerts(alerts),
      () => {}, // The list then comes with the next change.
    );
  }

  /** Clears what belongs to the connection that just ended. */
  #lost(): void {
    this.#socket = null;
    for (const { reject, timer } of this.#pending.values()) {
      clearTimeout(timer);
      reject(new Disconnected('The connection was lost. Try again when it is back.'));
    }
    this.#pending.clear();
  }

  #message(text: string): void {
    const message = parse(text);
    if (message?.type === 'update' && typeof message.update === 'object' && message.update) {
      let update = message.update as Update;
      let watched = this.#watched;
      // Its services are not those that were asked for last.
      if (this.#renamed) {
        update = { ...update, services: null };
        watched = { ...watched, services: false };
      }
      const isNamed = this.#named.length > 0;
      const before = this.state.live;
      const live = apply(isNamed ? { ...before, services: this.#some } : before, update);
      if (isNamed) this.#some = live.services;
      // Without names, an empty list is one that could not be read, as before the first one.
      else if (live.services.length === 0) live.services = NOTHING.services;
      const oldest = live.time - TREND_MS;
      const trend = this.state.trend.filter((point) => point.time > oldest && point.time < live.time);
      const recent = remember(this.state.recent, live, watched);
      this.#set({
        live: isNamed ? { ...live, services: before.services } : live,
        // Without what this reading cannot tell, as in the other graphs.
        trend: [...trend, sample(live, told(recent.at(-1)!))],
        ahead: live.time - Date.now(),
        recent,
      });
    } else if (message?.type === 'alerts') {
      this.#alerts(message.alerts);
    } else if (message?.type === 'source') {
      // Alerts from before no longer count without the agent.
      this.#set(message.agent === false ? { agent: false, alerts: [] } : { agent: true });
    } else if (message?.type === 'reply') {
      if (message.id === this.#renamed) this.#renamed = 0;
      const pending = this.#pending.get(message.id as number);
      if (!pending) return;
      this.#pending.delete(message.id as number);
      clearTimeout(pending.timer);
      pending.resolve(message.reply);
    }
  }

  #alerts(value: unknown): void {
    const alerts = list(value, isAlert, 1000);
    if (alerts) this.#set({ alerts });
  }

  async #ask(request: Request, expected: string, patience = REPLY_MS): Promise<unknown> {
    const reply = (await this.#call(request, patience)) as { type?: unknown; value?: unknown } | null;
    switch (reply?.type) {
      case expected:
        return reply.value;
      case 'denied':
        throw new Error(`The machine does not permit this ${this.#device} to do that.`);
      case 'failed':
        throw new MachineSaid(cleanText(String(reply.value), 500));
      default:
        throw new Error(explain('protocol'));
    }
  }

  #call(request: Request, patience: number): Promise<unknown> {
    return new Promise((resolve, reject) => {
      if (this.state.status !== 'online' || !this.#socket) {
        return reject(new Disconnected('Not connected to the machine.'));
      }
      const isTooNew = (SINCE.requests[request.type] ?? 1) > this.state.level;
      if (isTooNew || (this.state.old && NOT_FOR_OLD.includes(request.type))) {
        return reject(new Error('Pocketop on the machine is too old for this. Update it there first.'));
      }
      const id = ++this.#lastId;
      // Rejects when it throws.
      const text = written({ id, request });
      if (new TextEncoder().encode(text).length > LONGEST_CALL) {
        return reject(new Error('This is too much text for the machine.'));
      }
      const timer = setTimeout(() => {
        this.#pending.delete(id);
        reject(new Error('The machine took too long to answer. Try again.'));
      }, patience);
      this.#pending.set(id, { resolve, reject, timer });
      this.#socket.send(text);
    });
  }

  /** Later in this turn, so that one screen can replace another without a stop in between. */
  #scheduleWatch(): void {
    Promise.resolve().then(() => this.#updateWatch());
  }

  #updateWatch(): void {
    if (this.state.status !== 'online') return;
    const { level } = this.state;
    const needs = { ...NO_NEEDS };
    const only = new Set<string>();
    let wantsAll = false;
    for (const watcher of this.#watchers) {
      for (const key in needs) needs[key as keyof Needs] ||= watcher[key as keyof Needs] ?? false;
      if (!watcher.services) continue;
      if (watcher.only) for (const name of watcher.only) only.add(name);
      else wantsAll = true;
    }
    // The same can be added up from all processes, only with more to send.
    if (needs.busiest && level < NEEDS_SINCE.busiest!) needs.processes = true;
    const before = this.#watched;
    // Without services, the names stay as they were, for the moments that still have the answer.
    let names = this.#named;
    if (needs.services) names = wantsAll || only.size > MOST_SERVICES ? [] : [...only].sort();
    const isRenamed = JSON.stringify(names) !== JSON.stringify(this.#named);
    if (JSON.stringify(needs) === JSON.stringify(before) && !isRenamed) return;
    this.#watched = needs;
    // Also the same names after a pause: what is left of the answer is old.
    if (isRenamed || (needs.services && !before.services && names.length > 0)) {
      // Moments with only some services must not be counted or drawn as all of them.
      if (this.#named.length > 0) {
        const recent = this.state.recent.map((one) => ({ ...one, watched: { ...one.watched, services: false } }));
        this.#set({ recent });
      }
      this.#named = names;
      this.#some = NOTHING.services;
      this.#renamed = this.#lastId + 1;
    }
    // The next update has all processes, but does not name those that ended meanwhile.
    if (needs.processes && !before.processes) this.#set({ live: { ...this.state.live, processes: [] } });
    // An older agent does not even know the names of the others.
    const known = Object.entries(needs).filter(([key]) => (NEEDS_SINCE[key as keyof Needs] ?? 1) <= level);
    // An older agent ignores the names, and sends all services.
    const request: Request = {
      type: 'watch',
      needs: Object.fromEntries(known) as Needs,
      ...(needs.services && names.length > 0 && { services: names }),
    };
    this.#ask(request, 'done').catch(() => {});
  }
}
