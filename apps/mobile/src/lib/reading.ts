// Reads all machines once, for the widgets and the notifications, while no screen is open.
import type { Alert, Battery, Event, Metric, Needs, Point, Series, Status, UsageSeries } from '@pocketop/protocol';

import { clean } from './check.ts';
import type { Connection, State } from './connection.ts';
import { fullest, percent, sum, told, type Live, type Moment } from './live.ts';
import { ALERT_EVENTS, type Message, type Report } from './notifications.ts';
import { busiestPrograms, slices } from './programs.ts';
import { combine } from './series.ts';

const DAY = 86_400_000;
/** One for each quarter of an hour. */
const DAY_POINTS = 97;
/** Android gives a task in the background more, but not for sure. */
const PATIENCE_MS = 25_000;
const MOST_EVENTS = 1000;
/** The layers of the memory, besides everything else. As many as on the page of the memory. */
const MOST_PROGRAMS = 5;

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
  disk: { mount: string; used: number; total: number } | null;
  /** Bytes per second. */
  network: { down: number; up: number } | null;
  /** Of all disks together, in bytes per second. */
  disks: { read: number; written: number } | null;
  battery: Battery | null;
  /** When the machine gave the whole `day` the last time. Missing when an older version saved it. */
  dayRead?: number | null;
  /** The last 24 hours. CPU, memory, disk and battery in percent. Empty when nothing is recorded. */
  day: Record<'cpu' | 'memory' | 'disk' | 'down' | 'up' | 'read' | 'written' | 'battery', Curve>;
  /**
   * The programs with the most memory now, the largest first: their part of `day.memory` in percent,
   * one for each of its points. Null when no widget shows it, or the agent cannot say it.
   */
  programs: { name: string; parts: number[] }[] | null;
};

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
  /** Also asks which programs had the memory, for a widget that shows it. */
  wantsPrograms: boolean;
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
export const NEEDS: Partial<Needs> = { cpu: true, memory: true, disks: true, networks: true, batteries: true };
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
  { machine, connection, isOwn, wantsValues, wantsDay, wantsPrograms }: Reader,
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
    const hasPrograms = wantsPrograms && !connection.state.tooOldFor.includes('usageOver');
    // The parts of the programs belong to its points, so both come together.
    const asksForDay = hasPrograms || (wantsDay && !isRecent(keeper.last(machine)?.dayRead, DAY_AGAIN_MS, now));
    const values = async () => {
      const live = await firstReading(connection, settled.signal, hasPrograms ? { ...NEEDS, busiest: true } : NEEDS);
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
      asksForDay && connection.history({ ...steps, metrics: METRICS }).then((value) => (found.series = value)),
      connection.status().then((value) => (found.status = value)),
    ]);
  };

  try {
    if (isOwn) connection.start();
    await Promise.race([read(), limit]);
    isOver = true;
    const before = keeper.last(machine);
    if (!found.live) return { machine, isReached, reading: before };
    const known = readingOf(found.live, found, before, Date.now());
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

/** The first values after asking for them that have everything, counted over long enough to be told. */
async function firstReading(connection: Connection, signal: AbortSignal, needs: Partial<Needs>): Promise<Live | null> {
  const stop = connection.watch(needs);
  const live = await follow(connection, signal, () => {
    const last = connection.state.recent.at(-1);
    return last && isWhole(last, needs) ? last.live : null;
  });
  stop();
  return live;
}

/** Also false for a time ahead, from before the clock of this phone was set back. */
const isRecent = (time: number | null | undefined, within: number, now: number): boolean =>
  typeof time === 'number' && time <= now && now - time < within;

/** A machine that did not answer the last times, and in which networks the phone was then. */
export type Miss = { count: number; last: number; networks: string };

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
  { recent, live: { time: latest }, ahead }: State,
  before: Reading | null,
  now: number,
): Reading | null {
  const moment = recent.findLast((one) => isWhole(one, NEEDS));
  if (!moment || ahead === null) return null;
  const { live } = moment;
  // `ahead` is about the latest update, and the clock of this phone went on just as fast.
  const time = live.time - ahead;
  // One from the future is from before the clock of this phone was set back.
  const isOlder = before !== null && before.time >= time && before.time <= now;
  if (latest < live.time || isOlder) return null;
  return withPoint(readingOf(live, { live, series: null, status: null, programs: null }, before, time), live, before);
}

/** With the live values at the end of the curves of before. */
function withPoint(reading: Reading, live: Live, before: Reading | null): Reading {
  const { cpu, memory, disk, network, disks, battery, day, peak } = reading;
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
  };
  const on = (curve: Curve, value: number | null | undefined): Curve => {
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

function readingOf(live: Live, { series, status, programs }: Found, before: Reading | null, now: number): Reading {
  const physical = live.networks.filter((network) => network.physical);
  const mount = fullest(live)?.mount;
  const disk = live.disks.find((disk) => disk.mount === mount);
  const { cpu, memory } = live;
  const day = series ? dayOf(series, live, mount) : (before?.day ?? NO_DAY);
  return {
    time: now,
    system: status?.system ?? before?.system ?? null,
    kernel: status ? status.kernel : (before?.kernel ?? null),
    cpu: cpu?.usage ?? null,
    peak: series ? peakOf(series, cpu?.usage ?? null) : (before?.peak ?? null),
    memory: memory && { used: memory.used, total: memory.total },
    disk: disk ? { mount: disk.mount, used: disk.used, total: disk.total } : null,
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
  };
}

function partsOf(programs: UsageSeries[], whole: Curve, total: number): Reading['programs'] {
  if (programs.length === 0 || !(total > 0)) return null;
  return programs.map(({ name, points }) => {
    const found = new Map(points.map(({ time, memory }) => [time, memory]));
    return { name: clean(name), parts: whole.map(([time]) => tenth(((found.get(time) ?? 0) / total) * 100)) };
  });
}

function dayOf(series: Series[], live: Live, mount: string | undefined): Reading['day'] {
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
