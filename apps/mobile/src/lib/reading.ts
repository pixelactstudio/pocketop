// Reads all machines once, for the widgets and the notifications, while no screen is open.
import type { Alert, Battery, Event, Metric, Needs, Point, Program, Series, Status, UsageSeries } from '@pocketop/protocol';
import { array, boolean, clean, isBattery, number, object, optional, string, word, type Check } from '@pocketop/client/check.ts';
import type { Connection, State } from '@pocketop/client/connection.ts';
import { allPower, POWER } from '@pocketop/client/energy.ts';
import { hottest, NOTHING, percent, sum, told, watts, type Live, type Moment } from '@pocketop/client/live.ts';
import { busiestPrograms, MEASURES, slices } from '@pocketop/client/programs.ts';
import { containerProblem } from '@pocketop/client/recording.ts';
import { combine } from '@pocketop/client/series.ts';

import { ALERT_EVENTS, type Message, type Report } from './notifications.ts';

const DAY = 86_400_000;
/** One for each quarter of an hour. */
const DAY_POINTS = 97;
/** Android gives a task in the background more, but not for sure. */
const PATIENCE_MS = 25_000;
const MOST_EVENTS = 1000;
/** The layers of the memory, besides everything else. As many as on the page of the memory. */
const MOST_PROGRAMS = 5;
/** The rows of the widget with the programs. The agent sends the six largest of each kind for sure. */
const MOST_ROWS = 6;
/** On the widget with the disk space. */
const MOST_DISKS = 3;

/**
 * The curves of a day are nearly all that a machine sends, and they get one point more in a quarter of
 * an hour. So a reading asks for them only when they are this old, and adds its own values until then.
 */
const DAY_AGAIN_MS = 55 * 60_000;

/** Time and value, in an order that is short when saved. */
export type Curve = [time: number, value: number][];

/** The few values of a machine that the widgets and the list of machines show. */
export type Reading = {
  /** When it was read, by the clock of this phone. */
  time: number;
  system: string | null;
  kernel: string | null;
  /** Percent. */
  cpu: number | null;
  /** The highest of the last 24 hours. The curve has the average of each quarter of an hour. */
  peak: number | null;
  memory: { used: number; total: number } | null;
  /** The one that will be full first. */
  disk: Space | null;
  /** The next two. Missing when an older version saved it. */
  otherDisks?: Space[] | null;
  /** Bytes per second. */
  network: { down: number; up: number } | null;
  /** Of all disks together, in bytes per second. */
  disks: { read: number; written: number } | null;
  battery: Battery | null;
  /** When the machine gave the whole `day` the last time. Missing when an older version saved it. */
  dayRead?: number | null;
  /** The last 24 hours. CPU, memory, disk and battery in percent. Empty when nothing is recorded. */
  day: Record<'cpu' | 'memory' | 'disk' | 'down' | 'up' | 'read' | 'written' | 'battery', Curve> & {
    /** The hottest sensor in °C, and the watts of processor and graphics cards. As below. */
    heat?: Curve | null;
    power?: Curve | null;
  };
  /**
   * The programs with the most memory now, the largest first: their part of `day.memory` in percent,
   * one for each of its points. Null when no widget shows it, or the agent cannot say it.
   */
  programs: { name: string; parts: number[] }[] | null;

  // Only for a widget that shows it. Missing when nobody has asked: that is not the same as none.
  /** `now` is null without a sensor. */
  heat?: Highest | null;
  /** `now` is null when nothing is measured. `tooOld`: only a newer agent can say what the processor draws. */
  power?: (Highest & { tooOld: boolean }) | null;
  /** Those with the most CPU and the most memory, the most first. */
  busiest?: { cpu: Busy[]; memory: Busy[] } | null;
  /** What was picked of its services and containers. */
  picked?: Picked[] | null;
};

export type Space = { mount: string; used: number; total: number };

/** The value now, and the highest of the last 24 hours. */
type Highest = { now: number | null; peak: number | null };

/** All programs of one name. `inside` is the container or service of the largest one. */
export type Busy = { name: string; inside: string | null; cpu: number; memory: number };

export type Picked = {
  /** See `pickOf`. */
  pick: string;
  /** `gone`: the machine does not have it any more. `unknown`: Pocketop there cannot see containers. */
  state: 'running' | 'stopped' | 'failed' | 'gone' | 'unknown';
  /** Of the last change. Containers do not say it. */
  since: number | null;
  /** Of a container, for its mark. */
  image?: string | null;
};

/** What a service or container is called in the settings of a widget: `service nginx.service`. */
export const pickOf = (kind: 'service' | 'container', name: string): string => `${kind} ${name}`;

/** Null for anything else. */
export function pickedOf(pick: string): { kind: 'service' | 'container'; name: string } | null {
  const [, kind, name] = /^(service|container) ([^]+)$/.exec(pick) ?? [];
  return name ? { kind: kind as 'service' | 'container', name } : null;
}

/** What the widgets of one machine show besides what every reading has. Each costs the machine more. */
export type Wants = {
  /** The memory of the last 24 hours by program. */
  layers: boolean;
  busiest: boolean;
  heat: boolean;
  /** Also its last 24 hours. */
  heatDay: boolean;
  power: boolean;
  /** Services and containers: see `pickOf`. */
  picks: string[];
};

export const NOTHING_MORE: Wants = { layers: false, busiest: false, heat: false, heatDay: false, power: false, picks: [] };

const NO_DAY: Reading['day'] = {
  cpu: [],
  memory: [],
  disk: [],
  down: [],
  up: [],
  read: [],
  written: [],
  battery: [],
};

export type Reader = {
  machine: string;
  connection: Connection;
  /** Made for this, and ended afterwards. The others belong to the open app. */
  isOwn: boolean;
  /** Also reads what the machine measures. Otherwise only its alerts. */
  wantsValues: boolean;
  /** Together with the last 24 hours, for the widgets. */
  wantsDay: boolean;
  /** For the widgets of this machine. */
  wants: Wants;
};

export type Result = {
  machines: {
    machine: string;
    /** It said what fires. Otherwise its notifications are as before. */
    isReached: boolean;
    /** The new one, or the last one with its old time. Null when it was never read. */
    reading: Reading | null;
  }[];
};

/** Where the results go, one machine after the other as they arrive. */
export type Keeper = {
  /** False when it was removed meanwhile. Then nothing of it is kept again. */
  knows(machine: string): boolean;
  /** `now` is that of the machine. */
  eventsFrom(machine: string, now: number): number;
  /** What it gives back counts as told already. */
  hear(report: Report): Message[];
  /** Right after `hear`, because Android can end the app while another machine does not answer. */
  tell(messages: Message[]): void;
  last(machine: string): Reading | null;
  keep(machine: string, reading: Reading): void;
};

/** What a reading takes from the live values. */
const NEEDS: Partial<Needs> = { cpu: true, memory: true, disks: true, networks: true, batteries: true };

/** The same with what the widgets of the machine show. */
export function needsFor({ layers, busiest, heat, power, picks }: Wants): Partial<Needs> {
  const kinds = picks.map((pick) => pickedOf(pick)?.kind);
  return {
    ...NEEDS,
    ...((layers || busiest) && { busiest: true }),
    ...(heat && { temperatures: true }),
    ...(power && { gpus: true }),
    ...(kinds.includes('service') && { services: true }),
    // The most expensive one: for this, the machine reads all processes.
    ...(kinds.includes('container') && { containers: true }),
  };
}

/** The services that the widgets show. */
const servicesOf = ({ picks }: Wants): string[] =>
  picks.flatMap((pick) => {
    const { kind, name } = pickedOf(pick) ?? {};
    return kind === 'service' ? [name!] : [];
  });

/**
 * What of it the open app reads for the widgets: see `feed`. Processes, services and containers would
 * cost the machine more than one reading when the next one is due.
 */
export const watchedFor = ({ heat, power }: Wants): Partial<Needs> => needsFor({ ...NOTHING_MORE, heat, power });
const METRICS: Metric[] = [
  'cpu.used_percent',
  'memory.used_percent',
  'disk.used_percent',
  'network.down_rate',
  'network.up_rate',
  'disk.read_rate',
  'disk.write_rate',
  'battery.percent',
];

const HEAT: Metric[] = ['temperature.celsius'];
const heatOf = (series: Series[]): Point[] => combine(series.filter(({ metric }) => HEAT.includes(metric)), 'max');

/**
 * Asks all machines at the same time, and is done after 25 seconds, whatever a machine does. One
 * that does not answer stays silent.
 */
export async function readAll(readers: Reader[], keeper: Keeper, patience = PATIENCE_MS): Promise<Result> {
  const end = Date.now() + patience;
  let timeIsUp = () => {};
  const limit = new Promise<void>((resolve) => (timeIsUp = resolve));
  const timer = setTimeout(timeIsUp, patience);
  // Android can hold back timers in the background, but not what machines send.
  const stops = readers.map(({ connection }) =>
    connection.subscribe(() => {
      if (Date.now() >= end) timeIsUp();
    }),
  );
  const machines = await Promise.all(readers.map((reader) => readOne(reader, keeper, limit)));
  clearTimeout(timer);
  for (const stop of stops) stop();
  return { machines };
}

type Found = { live: Live | null; series: Series[] | null; status: Status | null; programs: UsageSeries[] | null };

async function readOne(
  { machine, connection, isOwn, wantsValues, wantsDay, wants }: Reader,
  keeper: Keeper,
  limit: Promise<void>,
): Promise<Result['machines'][number]> {
  const now = Date.now();
  let isOver = false;
  let isReached = false;
  const found: Found = { live: null, series: null, status: null, programs: null };
  const settled = new AbortController();

  const events = async (): Promise<Event[]> => {
    const there = await connection.time();
    // Without a history there are none, and then the alerts alone have to do.
    const range = { from: keeper.eventsFrom(machine, there), to: there + DAY };
    return connection.events(range, MOST_EVENTS, ALERT_EVENTS).catch(() => []);
  };
  const report = async () => {
    const known = await events();
    // Asked last, so that they are newer than the events.
    const alerts: Alert[] = await connection.firing();
    const time = await connection.time();
    if (isOver || !keeper.knows(machine)) return;
    const messages = keeper.hear({ machine, time, alerts, events: known });
    isReached = true;
    if (messages.length > 0) keeper.tell(messages);
  };
  const read = async () => {
    if (!(await comesOnline(connection, settled.signal))) return;
    if (!wantsValues) return report();
    // With the same range and number of points, the agent answers with the same times.
    const steps = { range: { from: now - DAY, to: now }, points: DAY_POINTS };
    const hasPrograms = wants.layers && !connection.state.tooOldFor.includes('usageOver');
    const before = keeper.last(machine);
    const lacks = (wants.heatDay && !before?.day.heat) || (wants.power && !before?.day.power);
    // The parts of the programs belong to its points, so both come together.
    const asksForDay = hasPrograms || (wantsDay && (lacks || !isRecent(before?.dayRead, DAY_AGAIN_MS, now)));
    const metrics = [...METRICS, ...(wants.heatDay ? HEAT : []), ...(wants.power ? POWER : [])];
    const values = async () => {
      const needs = needsFor({ ...wants, layers: hasPrograms });
      const live = await firstReading(connection, settled.signal, needs, -1, servicesOf(wants));
      found.live = live;
      if (!live || !hasPrograms) return;
      const largest = slices(busiestPrograms(live).programs, 'memory', MOST_PROGRAMS, 0).slices;
      if (largest.length === 0) return;
      const names = largest.map(({ name }) => name);
      const usage = await connection.usageOver({ ...steps, by: 'app', names });
      found.programs = names.flatMap((name) => usage.find((one) => one.name === name) ?? []);
    };
    await Promise.allSettled([
      report(),
      values(),
      asksForDay && connection.history({ ...steps, metrics }).then((value) => (found.series = value)),
      connection.status().then((value) => (found.status = value)),
    ]);
  };

  try {
    if (isOwn) connection.start();
    await Promise.race([read(), limit]);
    isOver = true;
    const before = keeper.last(machine);
    if (!found.live) return { machine, isReached, reading: before };
    const isTooOld = connection.state.tooOldFor.includes('processorWatts');
    const known = readingOf(found.live, found, before, Date.now(), wants, isTooOld);
    const reading = found.series ? { ...known, dayRead: now } : withPoint(known, found.live, before);
    if (keeper.knows(machine)) keeper.keep(machine, reading);
    return { machine, isReached, reading };
  } catch {
    // Such as a full disk. The others are read all the same.
    return { machine, isReached, reading: keeper.last(machine) };
  } finally {
    isOver = true;
    settled.abort();
    if (isOwn) connection.stop();
  }
}

/** What the list of machines shows besides the live values: the system and the CPU of a day. */
export function rowReading(before: Reading | null, status: Status, series: Series[], now: number): Reading {
  const nothing = { cpu: null, peak: null, memory: null, disk: null, network: null, disks: null, battery: null, programs: null };
  const cpu = curveOf(combine(series.filter((one) => one.metric === 'cpu.used_percent'), 'sum'));
  // The time stays that of the other values.
  const reading = before ?? { time: now, ...nothing, day: NO_DAY };
  return { ...reading, system: status.system, kernel: status.kernel, day: { ...reading.day, cpu } };
}

/** Waits until `find` finds something in the state, or gives up with null. */
function follow<T>(connection: Connection, signal: AbortSignal, find: () => T | null): Promise<T | null> {
  return new Promise((resolve) => {
    const finish = (value: T | null) => {
      stop();
      signal.removeEventListener('abort', giveUp);
      resolve(value);
    };
    const giveUp = () => finish(null);
    const look = () => {
      const value = find();
      if (value !== null) finish(value);
    };
    const stop = connection.subscribe(look);
    signal.addEventListener('abort', giveUp);
    look();
  });
}

/** False when no address leads to the machine, or when it says no. */
async function comesOnline(connection: Connection, signal: AbortSignal): Promise<boolean> {
  const online = await follow(connection, signal, () => {
    const { status } = connection.state;
    return status === 'online' ? true : status === 'connecting' ? null : false;
  });
  return online === true;
}

/**
 * The first values after asking for them that have everything, counted over long enough to be told.
 * That takes two updates, and the services would come whole with both, because their memory changes
 * all the time. They are most of what a machine sends, so they are only watched until they are there.
 */
async function firstReading(
  connection: Connection,
  signal: AbortSignal,
  { services, ...needs }: Partial<Needs>,
  /** Only values that are newer, by the clock of the machine. */
  after = -1,
  /** The only services that are asked for. All without it. */
  only?: string[],
): Promise<Live | null> {
  const stop = connection.watch(needs);
  let stopServices = services ? connection.watch({ services, only }) : null;
  const live = await follow(connection, signal, () => {
    const last = connection.state.recent.at(-1);
    if (!last || last.live.time <= after || (stopServices && !last.watched.services)) return null;
    if (stopServices && last.live.services.length > 0) {
      stopServices();
      stopServices = null;
    }
    return isWhole(last, needs) ? last.live : null;
  });
  stop();
  stopServices?.();
  return live;
}

/** Less than what counts as fresh when the app leaves the screen: see `FRESH_MS` in phone.ts. */
const FEED_MS = 40_000;

/**
 * Keeps new values for the widgets in the state of a connection, on whatever page the app is. It
 * watches them only for a moment, again and again, because all machines would send them every second.
 * Returns a function that ends this.
 */
export function feed(connection: Connection, needs: Partial<Needs>): () => void {
  const end = new AbortController();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const turn = async () => {
    const last = connection.state.recent.at(-1);
    // After a change of what is watched, a machine sends all processes again. That is more than a
    // reading costs after the app has left.
    if (!last?.watched.processes) await firstReading(connection, end.signal, needs, last?.live.time);
    if (!end.signal.aborted) timer = setTimeout(turn, FEED_MS);
  };
  void turn();
  return () => {
    end.abort();
    clearTimeout(timer);
  };
}

/** Also false for a time ahead, from before the clock of this phone was set back. */
const isRecent = (time: number | null | undefined, within: number, now: number): boolean =>
  typeof time === 'number' && time <= now && now - time < within;

/** A machine that did not answer the last times, and in which networks the phone was then. */
export type Miss = { count: number; last: number; networks: string };

const isCurve: Check<Curve> = array(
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
    cpu: isCurve,
    memory: isCurve,
    disk: isCurve,
    down: isCurve,
    up: isCurve,
    read: isCurve,
    written: isCurve,
    battery: isCurve,
    heat: optional(isCurve),
    power: optional(isCurve),
  }),
  programs: optional(
    array(object<NonNullable<Reading['programs']>[number]>({ name: string, parts: array(number, 1000) }), 10),
  ),
  heat: optional(object<NonNullable<Reading['heat']>>({ now: optional(number), peak: optional(number) })),
  power: optional(object<NonNullable<Reading['power']>>({ now: optional(number), peak: optional(number), tooOld: boolean })),
  busiest: optional(object<NonNullable<Reading['busiest']>>({ cpu: array(isBusy, 20), memory: array(isBusy, 20) })),
  picked: optional(array(object<Picked>({ pick: string, state: word, since: optional(number), image: optional(string) }), 100)),
});

const MOST_MISSES = 3;
const LONGEST_REST_MS = 60 * 60_000;

/** One more attempt without an answer. */
export function missed(before: Miss | undefined, networks: string, now: number): Miss {
  return { count: before?.networks === networks ? before.count + 1 : 1, last: now, networks };
}

/**
 * An attempt that fails keeps the phone awake for 25 seconds, ten times as long as one that works. So
 * after three in a row, a machine gets the next one after half an hour, and then after one hour each.
 * It gets one at once when the phone is in another network, or when the open app has seen it.
 */
export function rests(miss: Miss | undefined, lastSeen: number | null, networks: string, now: number): boolean {
  if (!miss || miss.count < MOST_MISSES || miss.networks !== networks || (lastSeen ?? 0) > miss.last) return false;
  // A little less, because the turns do not come to the second.
  const rest = miss.count === MOST_MISSES ? LONGEST_REST_MS / 2 : LONGEST_REST_MS;
  return isRecent(miss.last, rest * 0.9, now);
}

const isWhole = (moment: Moment, needs: Partial<Needs>): boolean =>
  moment.live.cpu !== null && Object.keys(needs).every((need) => told(moment)[need as keyof Needs]);

/** Two points of a day that are closer than this do not both stay. */
const CLOSEST_MS = 5 * 60_000;

/**
 * The newest values that the open app has seen, for the widgets when it leaves the screen. Null
 * without a moment that has all of them, and when the last reading is not older.
 */
export function seenReading(
  { recent, live: { time: latest }, ahead, tooOldFor }: State,
  before: Reading | null,
  now: number,
  wants = NOTHING_MORE,
): Reading | null {
  // The layers stay those of the day before.
  const needs = needsFor({ ...wants, layers: false });
  const moment = recent.findLast((one) => isWhole(one, needs));
  if (!moment || ahead === null) return null;
  const { live } = moment;
  // `ahead` is about the latest update, and the clock of this phone went on just as fast.
  const time = live.time - ahead;
  // One from the future is from before the clock of this phone was set back.
  const isOlder = before !== null && before.time >= time && before.time <= now;
  if (latest < live.time || isOlder) return null;
  const found = { live, series: null, status: null, programs: null };
  return withPoint(readingOf(live, found, before, time, wants, tooOldFor.includes('processorWatts')), live, before);
}

/** With the live values at the end of the curves of before. */
function withPoint(reading: Reading, live: Live, before: Reading | null): Reading {
  const { cpu, memory, disk, network, disks, battery, day, peak, heat, power } = reading;
  const values: Record<keyof Reading['day'], number | null | undefined> = {
    cpu,
    // The parts of the programs belong to its points, and nobody has asked for theirs of now.
    memory: memory && !reading.programs ? percent(memory.used, memory.total) : null,
    disk: disk && disk.mount === before?.disk?.mount ? percent(disk.used, disk.total) : null,
    down: network?.down,
    up: network?.up,
    read: disks?.read,
    written: disks?.written,
    battery: battery?.percent,
    heat: heat?.now,
    power: power?.now,
  };
  const on = (curve: Curve | null | undefined, value: number | null | undefined): Curve | null | undefined => {
    if (!curve) return curve;
    const [last, other] = [curve.at(-1)?.[0], curve.at(-2)?.[0]];
    // Nothing is recorded, or the machine set its clock back.
    if (typeof value !== 'number' || last === undefined || last >= live.time) return curve;
    const kept = other !== undefined && last - other < CLOSEST_MS ? curve.slice(0, -1) : curve;
    return [...kept.filter(([time]) => time > live.time - DAY), [live.time, tenth(value)]];
  };
  const names = Object.keys(day) as (keyof Reading['day'])[];
  return {
    ...reading,
    peak: peak === null || cpu === null ? peak : Math.max(peak, cpu),
    day: Object.fromEntries(names.map((name) => [name, on(day[name], values[name])])) as Reading['day'],
  };
}

function readingOf(
  live: Live,
  { series, status, programs }: Found,
  before: Reading | null,
  now: number,
  wants: Wants,
  isTooOld: boolean,
): Reading {
  const physical = live.networks.filter((network) => network.physical);
  // The first one stays first among equals.
  const [disk = null, ...otherDisks] = live.disks
    .map(({ mount, used, total }) => ({ mount, used, total }))
    .sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total))
    .slice(0, MOST_DISKS);
  const { cpu, memory } = live;
  const day = series ? dayOf(series, live, disk?.mount, wants) : (before?.day ?? NO_DAY);
  const heat = hottest(live);
  /** With the record of the day, or as long as that is kept, with the peak from before. */
  const highest = (value: number | null, of: (series: Series[]) => Point[], last: Highest | null | undefined): Highest => {
    const peaks = series ? of(series).map(({ peak }) => peak) : [last?.peak ?? -Infinity];
    const peak = Math.max(value ?? -Infinity, ...peaks);
    return { now: value, peak: Number.isFinite(peak) ? peak : null };
  };
  return {
    time: now,
    system: status?.system ?? before?.system ?? null,
    kernel: status ? status.kernel : (before?.kernel ?? null),
    cpu: cpu?.usage ?? null,
    peak: series ? peakOf(series, cpu?.usage ?? null) : (before?.peak ?? null),
    memory: memory && { used: memory.used, total: memory.total },
    disk,
    otherDisks,
    network:
      physical.length > 0
        ? { down: sum(physical, (one) => one.downRate), up: sum(physical, (one) => one.upRate) }
        : null,
    disks:
      live.disks.length > 0
        ? { read: sum(live.disks, (one) => one.readRate), written: sum(live.disks, (one) => one.writeRate) }
        : null,
    battery: live.batteries[0] ?? null,
    dayRead: before?.dayRead ?? null,
    day,
    // They belong to the points of the day, so they are old together with it.
    programs: series ? programs && memory && partsOf(programs, day.memory, memory.total) : (before?.programs ?? null),
    ...(wants.heat && { heat: highest(heat, heatOf, before?.heat) }),
    ...(wants.power && { power: { ...highest(watts(live), allPower, before?.power), tooOld: isTooOld } }),
    ...(wants.busiest && { busiest: { cpu: busyBy(live, 'cpu'), memory: busyBy(live, 'memory') } }),
    ...(wants.picks.length > 0 && { picked: wants.picks.flatMap((pick) => stateOf(pick, live, status)) }),
  };
}

/** Several programs of one name are one row, as in the layers of the memory. */
function busyBy(live: Live, measure: 'cpu' | 'memory'): Busy[] {
  const { programs } = busiestPrograms(live);
  const value = MEASURES[measure];
  return slices(programs, measure, MOST_ROWS, 0).slices.map(({ name, cpu, memory }) => {
    const own = programs.filter((one) => one.name === name);
    const { container, service } = own.reduce((most: Program, one) => (value(one) > value(most) ? one : most));
    return { name, inside: container ?? service, cpu, memory };
  });
}

function stateOf(pick: string, { services, containers }: Live, status: Status | null): Picked[] {
  const { kind, name } = pickedOf(pick) ?? {};
  if (!kind) return [];
  if (kind === 'service') {
    const service = services.find((one) => one.name === name);
    // Before the first answer, and when they cannot be read, there is no list at all. An empty one
    // that came says that none of those that were asked for is there.
    if (!service) return [{ pick, state: services === NOTHING.services ? 'unknown' : 'gone', since: null }];
    const isDown = service.state === 'failed' || service.state === 'stopped';
    // One that starts or stops right now counts as running until the next reading.
    return [{ pick, state: isDown ? (service.state as 'failed' | 'stopped') : 'running', since: service.since }];
  }
  const container = containers.find((one) => one.name === name);
  if (container) return [{ pick, state: container.running ? 'running' : 'stopped', since: null, image: container.image }];
  // Without access to the engine, the machine sends none, or only those of another engine.
  const isKnown = containers.length > 0 && containerProblem(status?.problems ?? []) === null;
  return [{ pick, state: isKnown ? 'gone' : 'unknown', since: null }];
}

function partsOf(programs: UsageSeries[], whole: Curve, total: number): Reading['programs'] {
  if (programs.length === 0 || !(total > 0)) return null;
  return programs.map(({ name, points }) => {
    const found = new Map(points.map(({ time, memory }) => [time, memory]));
    return { name: clean(name), parts: whole.map(([time]) => tenth(((found.get(time) ?? 0) / total) * 100)) };
  });
}

function dayOf(series: Series[], live: Live, mount: string | undefined, wants: Wants): Reading['day'] {
  const isPhysical = (name: string) => live.networks.some((one) => one.name === name && one.physical);
  const of = (metric: Metric, counts: (label: string) => boolean = () => true) =>
    combine(
      series.filter((one) => one.metric === metric && counts(one.label)),
      'sum',
    );
  return {
    cpu: curveOf(of('cpu.used_percent')),
    memory: curveOf(of('memory.used_percent')),
    disk: curveOf(of('disk.used_percent', (label) => label === mount)),
    down: curveOf(of('network.down_rate', isPhysical)),
    up: curveOf(of('network.up_rate', isPhysical)),
    read: curveOf(of('disk.read_rate')),
    written: curveOf(of('disk.write_rate')),
    battery: curveOf(of('battery.percent', (label) => label === '0' || label === '')),
    ...(wants.heatDay && { heat: curveOf(heatOf(series)) }),
    ...(wants.power && { power: curveOf(allPower(series)) }),
  };
}

function peakOf(series: Series[], now: number | null): number | null {
  const peaks = series.filter(({ metric }) => metric === 'cpu.used_percent').flatMap(({ points }) => points);
  return peaks.reduce((most: number | null, { peak }) => Math.max(most ?? 0, peak), now);
}

const tenth = (value: number): number => Math.round(value * 10) / 10;

const curveOf = (points: Point[]): Curve =>
  points.map(({ time, average }) => [time, tenth(average)]);

/** For the functions that draw. */
export const pointsOf = (curve: Curve): Point[] =>
  curve.map(([time, value]) => ({ time, average: value, peak: value }));
