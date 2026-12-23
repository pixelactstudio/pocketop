// The state machine for one machine: connect, prove who we are, stay connected, ask for things.
import type {
  Alert,
  AlertRule,
  Event,
  HistoryQuery,
  Needs,
  Permissions,
  ProcessesAt,
  ReceiverInfo,
  Request,
  Series,
  Status as AgentStatus,
  TimeRange,
  Update,
  UsageTotal,
} from '@pocketop/protocol';

import {
  isAlert,
  isEvent,
  isProcessesAt,
  isReceiver,
  isRule,
  isSeries,
  isStatus,
  isUsage,
  isWelcome,
  list,
  type Welcome,
} from './check.ts';
import type { PairingLink } from './link.ts';
import { apply, NO_NEEDS, NOTHING, sample, TREND_MS, type Live, type Sample } from './live.ts';
import { explain, isFinal } from './reasons.ts';
import type { Socket, Transport } from './transport.ts';

const HANDSHAKE_MS = 15_000;
const REPLY_MS = 20_000;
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
      | 'testReceiver';
  }
>;

export type Status = 'off' | 'connecting' | 'online' | 'offline' | 'refused';

export type State = {
  status: Status;
  /** Why it is offline or refused, as a sentence. */
  problem: string | null;
  hostName: string;
  permissions: Permissions;
  /** The agent is from before alert rules and receivers could be changed from here. */
  old: boolean;
  /** Goes up when this app may have changed rules or receivers, so that lists are asked for again. */
  edits: number;
  live: Live;
  trend: Sample[];
  alerts: Alert[];
};

export type Address = { hosts: string[]; fingerprint: string; key: string; device: string };

/** Not an answer from the machine. Asking again makes sense once it is online. */
export class Disconnected extends Error {}

type Pending = { resolve(value: unknown): void; reject(error: Error): void; timer: Timer };
type Timer = ReturnType<typeof setTimeout>;

/** One attempt to get past the handshake. Ends in exactly one of the two callbacks. */
function handshake(
  transport: Transport,
  target: Parameters<Transport>[0],
  on: {
    welcome(welcome: Welcome): void;
    failed(reason: string): void;
    message(text: string): void;
    closed(reason: string): void;
  },
): Socket {
  let welcomed = false;
  const fail = (reason: string) => {
    clearTimeout(timer);
    socket.close();
    if (welcomed) on.closed(reason);
    else on.failed(reason);
  };
  const socket = transport(target, {
    message(text) {
      if (welcomed) return on.message(text);
      const message = parse(text);
      if (isWelcome(message)) {
        welcomed = true;
        clearTimeout(timer);
        on.welcome(message);
      } else {
        const reason = message?.type === 'denied' && message.reason;
        fail(typeof reason === 'string' ? reason : 'protocol');
      }
    },
    closed: fail,
  });
  const timer = setTimeout(() => fail('network'), HANDSHAKE_MS);
  return {
    send: socket.send,
    close() {
      clearTimeout(timer);
      socket.close();
    },
  };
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
    hostName: '',
    permissions: { kill: false, services: false, alerts: false },
    old: false,
    edits: 0,
    live: NOTHING,
    trend: [],
    alerts: [],
  };

  readonly #transport: Transport;
  readonly #address: Address;
  readonly #listeners = new Set<() => void>();
  readonly #watchers = new Set<Partial<Needs>>();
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
  /** A reason that says more than "no answer", from any address of this round. */
  #reason: string | null = null;
  #watched = NO_NEEDS;

  constructor(transport: Transport, address: Address) {
    this.#transport = transport;
    this.#address = address;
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
    this.#set({ status: 'connecting' });
    this.#open(0);
  }

  stop(): void {
    clearTimeout(this.#retry);
    this.#socket?.close();
    this.#lost();
    this.#set({ status: 'off', problem: null });
  }

  /** Streams these metrics until the returned function is called. */
  watch(needs: Partial<Needs>): () => void {
    this.#watchers.add(needs);
    this.#scheduleWatch();
    return () => {
      this.#watchers.delete(needs);
      this.#scheduleWatch();
    };
  }

  async history(query: HistoryQuery): Promise<Series[]> {
    return list(await this.#ask({ type: 'history', query }, 'history'), isSeries, 1000) ?? [];
  }

  /** What each app used, or with `app`, each address that it talked to. */
  async usage(range: TimeRange, app: string | null = null): Promise<UsageTotal[]> {
    const request: Request = { type: 'usage', range, by: app === null ? 'app' : 'remote', app };
    return list(await this.#ask(request, 'usage'), isUsage, 5000) ?? [];
  }

  async processesAt(time: number): Promise<ProcessesAt> {
    const value = await this.#ask({ type: 'processesAt', time }, 'processesAt');
    if (!isProcessesAt(value)) throw new Error(explain('protocol'));
    return value;
  }

  async events(range: TimeRange, limit: number): Promise<Event[]> {
    const request: Request = { type: 'events', range, kinds: [], limit };
    return list(await this.#ask(request, 'events'), isEvent, limit) ?? [];
  }

  async status(): Promise<AgentStatus> {
    const value = await this.#ask({ type: 'status' }, 'status');
    if (!isStatus(value)) throw new Error(explain('protocol'));
    return value;
  }

  async rules(): Promise<AlertRule[]> {
    return list(await this.#ask({ type: 'alertRules' }, 'alertRules'), isRule, 1000) ?? [];
  }

  async receivers(): Promise<ReceiverInfo[]> {
    return list(await this.#ask({ type: 'receivers' }, 'receivers'), isReceiver, 1000) ?? [];
  }

  /** Does something on the machine, or fails with the reason. */
  async act(request: Action): Promise<void> {
    if (request.type === 'testReceiver') return void (await this.#ask(request, 'done', TEST_MS));
    try {
      await this.#ask(request, 'done');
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
    if (tried === 0) this.#reason = null;
    const host = hosts[this.#host % hosts.length]!;
    this.#socket = handshake(
      this.#transport,
      { host, fingerprint, key, device },
      {
        welcome: (welcome) => this.#welcome(welcome),
        failed: (reason) => {
          this.#socket = null;
          this.#failed(reason, tried + 1);
        },
        message: (text) => this.#message(text),
        closed: (reason) => {
          this.#lost();
          // It sends what it must not, and would do so again.
          if (reason === 'protocol') return this.#set({ status: 'refused', problem: explain(reason) });
          // One that keeps breaking right away gets longer and longer pauses.
          if (Date.now() - this.#since > LONGEST_PAUSE_MS) this.#rounds = 0;
          this.#later('connecting', null);
        },
      },
    );
  }

  #failed(reason: string, tried: number): void {
    if (isFinal(reason)) return this.#set({ status: 'refused', problem: explain(reason) });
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
    this.#set({ status, problem });
    this.#retry = setTimeout(() => this.#open(0), pause);
  }

  #welcome({ permissions, hostName }: Welcome): void {
    this.#since = Date.now();
    this.#watched = NO_NEEDS;
    const { kill, services, alerts } = permissions;
    this.#set({
      status: 'online',
      problem: null,
      permissions: { kill, services, alerts: alerts ?? false },
      old: typeof alerts !== 'boolean',
      hostName,
      trend: [],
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
      const live = apply(this.state.live, message.update as Update);
      const oldest = live.time - TREND_MS;
      const trend = this.state.trend.filter((point) => point.time > oldest && point.time < live.time);
      this.#set({ live, trend: [...trend, sample(live, this.#watched)] });
    } else if (message?.type === 'alerts') {
      this.#alerts(message.alerts);
    } else if (message?.type === 'reply') {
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
        throw new Error('The machine does not permit this phone to do that.');
      case 'failed':
        throw new Error(String(reply.value).slice(0, 500));
      default:
        throw new Error(explain('protocol'));
    }
  }

  #call(request: Request, patience: number): Promise<unknown> {
    return new Promise((resolve, reject) => {
      if (this.state.status !== 'online' || !this.#socket) {
        return reject(new Disconnected('Not connected to the machine.'));
      }
      if (this.state.old && NOT_FOR_OLD.includes(request.type)) {
        return reject(new Error('Pocketop on the machine is too old for this. Update it there first.'));
      }
      const id = ++this.#lastId;
      const text = JSON.stringify({ id, request });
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
    const needs = { ...NO_NEEDS };
    for (const watcher of this.#watchers) {
      for (const key in needs) needs[key as keyof Needs] ||= watcher[key as keyof Needs] ?? false;
    }
    const before = this.#watched;
    if (JSON.stringify(needs) === JSON.stringify(before)) return;
    this.#watched = needs;
    // The next update has all processes, but does not name those that ended meanwhile.
    if (needs.processes && !before.processes) this.#set({ live: { ...this.state.live, processes: [] } });
    this.#ask({ type: 'watch', needs }, 'done').catch(() => {});
  }
}
