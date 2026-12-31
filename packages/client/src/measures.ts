// What the pages of one measurement add up and put into words: the times below a graph, the parts
// of a whole, the apps of a moment and the holes in the records.
import type { AlertRule, Battery, Cpu, Disk, DiskHealth, Needs, Point, ProcessUsage, Program, TimeRange, UsageTotal } from '@pocketop/protocol';

import { same, testsOf } from './condition.ts';
import type { Gap } from './events.ts';
import { clock, count, date, diskUse, free, month, plural, share, span, weekday } from './format.ts';
import type { Nearness } from './health.ts';
import { shortKernel } from './kernels.ts';
import { told, type Live, type Moment } from './live.ts';
import { capital, unitName } from './said.ts';
import { sensorName } from './sensors.ts';
import type { RANGES } from './series.ts';

export type SpanName = (typeof RANGES)[number]['name'];

/** `11.2`, or with two digits below one: `0.12`. */
export const loadText = (load: number): string => load.toFixed(load < 1 ? 2 : 1);

/** `Ryzen 9 7950X` for a processor, without its maker and what every one of them says. */
export function processorName(model: string): string {
  const short = model
    .replace(/\((?:R|TM)\)|@.*$|\b(?:AMD|Intel|CPU|Processor|\d+-Core)\b|\bwith .*$/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  return short || model;
}

type Traffic = { time: number; downBytes: number; upBytes: number };

/**
 * What went in each hour or day of the phone. The agent cuts at whole steps of UTC, so it is asked
 * in smaller ones, which are added up here.
 */
export function trafficPer(points: Traffic[], startOf: (time: number) => number): Traffic[] {
  const found = new Map<number, Traffic>();
  for (const { time, downBytes, upBytes } of points) {
    const start = startOf(time);
    const bar = found.get(start) ?? { time: start, downBytes: 0, upBytes: 0 };
    found.set(start, { time: start, downBytes: bar.downBytes + downBytes, upBytes: bar.upBytes + upBytes });
  }
  return [...found.values()].sort((a, b) => a.time - b.time);
}

/** `Linux 6.12`, or for Windows its version such as `25H2`. */
export function kernelName(kernel: string, system: string): string {
  if (/^windows/i.test(system)) return kernel;
  return `${/^macos/i.test(system) ? 'Darwin' : 'Linux'} ${shortKernel(kernel)}`;
}

/** A chosen moment, as precise as the span can tell it apart. */
export function momentText(span: SpanName, time: number): string {
  if (span === 'Week') return `${weekday(time)} ${clock(time)}`;
  if (span === 'Month') return `${date(time)} ${clock(time)}`;
  return span === 'Year' ? date(time) : clock(time);
}

export type Ticks = {
  ticks: { time: number; label: string }[];
  /** Upright lines when they do not stand at the ticks. */
  upright?: number[];
};

/** The times below a recorded graph, in the time of the phone. */
export function ticksOf(span: SpanName, { from, to }: TimeRange): Ticks {
  /** A label that stands at an edge would be cut off. */
  const inside = (time: number) => time > from + (to - from) * 0.04 && time < to - (to - from) * 0.04;
  /** Every local time from the one before `from` on that `next` steps to. */
  const walk = (start: (date: Date) => void, next: (date: Date) => void) => {
    const date = new Date(from);
    start(date);
    const times: number[] = [];
    for (; date.getTime() < to; next(date)) if (date.getTime() > from) times.push(date.getTime());
    return times;
  };
  const labelled = (times: number[], label: (time: number) => string) =>
    times.filter(inside).map((time) => ({ time, label: label(time) }));

  if (span === 'Hour') {
    const quarters = walk(
      (date) => date.setMinutes(0, 0, 0),
      (date) => date.setMinutes(date.getMinutes() + 15),
    );
    return { ticks: labelled(quarters, clock) };
  }
  if (span === 'Day') {
    const sixths = walk(
      (date) => date.setHours(0, 0, 0, 0),
      (date) => date.setHours(date.getHours() + 6),
    );
    return { ticks: labelled(sixths, clock) };
  }
  if (span === 'Year') {
    const months = walk(
      (date) => {
        date.setDate(1);
        date.setHours(0, 0, 0, 0);
        date.setMonth(date.getMonth() - (date.getMonth() % 2) + 1);
        if (date.getTime() > from) date.setMonth(date.getMonth() - 2);
      },
      (date) => date.setMonth(date.getMonth() + 2),
    );
    return { ticks: labelled(months, month) };
  }
  const midnights = walk(
    (date) => date.setHours(0, 0, 0, 0),
    (date) => date.setDate(date.getDate() + 1),
  );
  if (span === 'Week') {
    const noons = walk(
      (date) => date.setHours(12, 0, 0, 0),
      (date) => date.setDate(date.getDate() + 1),
    );
    return { ticks: labelled(noons, weekday), upright: midnights };
  }
  // Every seventh day, counted back from the newest.
  return { ticks: labelled(midnights.filter((_, i) => (midnights.length - 1 - i) % 7 === 0), date) };
}

/** As the store names it: `kworker/3:1` is `kworker`. */
export const appName = (name: string): string => {
  const slash = name.indexOf('/');
  return slash > 0 ? name.slice(0, slash) : name;
};

export type By = 'cpu' | 'memory' | 'disk' | 'network';

type Used = Pick<ProcessUsage, 'name' | 'cpuMs' | 'memory' | 'readBytes' | 'writtenBytes' | 'downBytes' | 'upBytes'>;

const AMOUNT: Record<By, (used: Omit<Used, 'name'>) => number> = {
  cpu: (used) => used.cpuMs,
  memory: (used) => used.memory,
  disk: (used) => used.readBytes + used.writtenBytes,
  network: (used) => used.downBytes + used.upBytes,
};

/** The names of the apps that used the most at one moment, such as `ffmpeg`, `restic`. */
export function topApps(processes: Used[], by: By, most = 3): string[] {
  const sums = new Map<string, number>();
  for (const process of processes) {
    const name = appName(process.name);
    sums.set(name, (sums.get(name) ?? 0) + AMOUNT[by](process));
  }
  return largest(sums, most);
}

/** The same from the totals of a range. */
export function topTotals(totals: UsageTotal[], by: By, most = 3): string[] {
  const sums = new Map(
    totals.map((total) => [total.name, AMOUNT[by]({ ...total, memory: total.memoryAverage })]),
  );
  return largest(sums, most);
}

function largest(sums: Map<string, number>, most: number): string[] {
  return [...sums]
    .filter(([name, amount]) => name && amount > 0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, most)
    .map(([name]) => name);
}

/**
 * The memory of these programs, and everything else that is used as the last part. In the order
 * of the names, so that a layer keeps its place over time.
 */
export function memoryParts(programs: Program[], names: string[], used: number): number[] {
  const parts = names.map((name) =>
    programs.reduce((sum, program) => (program.name === name ? sum + program.memory : sum), 0),
  );
  return [...parts, Math.max(0, used - parts.reduce((sum, part) => sum + part, 0))];
}

/** Why nothing was recorded, and from when to when. */
export function gapWords({ why, from, to }: Gap, now: number): { label: string; time: string } {
  const label = { asleep: 'Asleep', off: 'Off', agent: 'Not recorded' }[why];
  return { label, time: now - to < 60_000 ? `since ${clock(from)}` : `${clock(from)} to ${clock(to)}` };
}

/** The sentence about a moment that lies in a gap. */
export const gapSentence = ({ why }: Gap): string =>
  ({ asleep: 'The machine was asleep', off: 'The machine was off', agent: 'Nothing was recorded then' })[why];

/**
 * Where one curve has no points although the machine was recording, such as a graphics card while
 * it sleeps. The times are those of its points and of the range.
 */
export function holes(times: number[], { from, to }: TimeRange, step: number): TimeRange[] {
  const longest = step * 2.5;
  const result: TimeRange[] = [];
  let before = from;
  for (const time of [...times, to]) {
    if (time - before > longest) result.push({ from: before, to: time });
    before = time;
  }
  return result;
}

/**
 * Several curves as samples of a graph, one for each time that any of them has. Null where one has
 * no point.
 */
export function together(lines: Point[][]): { time: number; values: (number | null)[] }[] {
  const found = lines.map((points) => new Map(points.map(({ time, average }) => [time, average])));
  const times = [...new Set(lines.flatMap((points) => points.map(({ time }) => time)))].sort((a, b) => a - b);
  return times.map((time) => ({ time, values: found.map((values) => values.get(time) ?? null) }));
}

/** The samples of a live graph with several values, from the moments in which `need` was watched. */
export function samplesOf(
  recent: Moment[],
  need: keyof Needs,
  values: (live: Live) => (number | null)[] | null,
): { time: number; values: (number | null)[] }[] {
  return recent.flatMap((moment) => {
    const { live } = moment;
    const found = told(moment)[need] ? values(live) : null;
    return found ? [{ time: live.time, values: found }] : [];
  });
}

/** `3 h 20 min left`, `1 h 5 min until full`, or what the battery does. */
export function batteryWords({ state, secondsLeft }: Battery): string {
  if (secondsLeft !== null && secondsLeft > 0 && (state === 'charging' || state === 'discharging')) {
    return `${span(secondsLeft * 1000)} ${state === 'charging' ? 'until full' : 'left'}`;
  }
  return { charging: 'Charging', discharging: 'On battery', full: 'Full', idle: 'Not charging' }[state];
}

/** A size as a number in the unit of another one, such as the parts beside `39.0 GB`. */
export function inUnit(bytes: number, unit: string): string {
  const value = bytes / 1024 ** Math.max(0, ['B', 'kB', 'MB', 'GB', 'TB', 'PB'].indexOf(unit));
  return value.toFixed(value < 99.95 ? 1 : 0);
}

/** The first rule that is on and watches from how full this disk is too full. */
export function diskLimit(rules: AlertRule[], mount: string): { name: string; percent: number } | null {
  for (const { on, settings } of rules) {
    const condition = on ? testsOf(settings.when) : null;
    const test = condition?.tests.find(({ what, compare }) => what === 'disk.used_percent' && compare.startsWith('>'));
    const isAbout =
      condition && (!condition.which || same(condition.which, mount)) && !settings.except.some((left) => same(left, mount));
    if (test && isAbout) return { name: settings.name, percent: test.limit };
  }
  return null;
}

const AREAS: Record<string, string> = {
  'cpu.used_percent': 'CPU',
  'memory.used_percent': 'Memory',
  'swap.used_percent': 'Swap',
  'disk.used_percent': 'Disk',
  'disk.free_bytes': 'Disk',
  'temperature.celsius': 'Temperature',
  'gpu.celsius': 'Graphics card temperature',
  'battery.percent': 'Battery',
  'process.cpu_percent': 'Busiest program',
  'process.memory_percent': 'Largest program',
  'service failed': 'Failed services',
};

/** What a rule watches in the words of the app, and which one of them. A rule of one's own keeps its name. */
export function watchedWords({ name, test, value, rule }: Nearness): { title: string; which: string } {
  const { settings, source } = rule;
  const what = testsOf(settings.when)?.state ?? test?.what ?? '';
  const title = source === 'own' || source === 'file' ? '' : (AREAS[what] ?? '');
  if (title === 'Disk') return { title: `Disk ${name}`.trim(), which: '' };
  // Which of several batteries, as the first one is `0`.
  if (what.startsWith('battery.')) return { title: title || capital(settings.name), which: batteryName(name) };
  if (what === 'temperature.celsius') return { title: title || capital(settings.name), which: sensorName(name) };
  const more = what === 'service failed' && (value ?? 0) > 1 ? ` and ${value! - 1} more` : '';
  return { title: title || capital(settings.name), which: name && unitName(name) + more };
}

/** `Battery 2` for the second one. Nothing for the first, which is the only one almost everywhere. */
export const batteryName = (position: string): string => (Number(position) > 0 ? `Battery ${Number(position) + 1}` : '');

/** What a processor says beside its use. A wait under 1% is nothing to see, as in the terminal. */
export function processorFacts({ clockMhz, ioWait, steal }: Cpu): { name: string; value: string }[] {
  const waited = (name: string, percent: number | null | undefined) =>
    (percent ?? 0) >= 1 ? [{ name, value: share(percent!) }] : [];
  return [
    ...(clockMhz ? [{ name: 'Clock speed', value: `${(clockMhz / 1000).toFixed(1)} GHz` }] : []),
    ...waited('Waiting for disks', ioWait),
    ...waited('Taken by the host', steal),
  ];
}

/** The short texts of a disk in a list. That it is failing or that inodes run out say more than the free space. */
export function diskWords({ used, total, readRate, writeRate, busy, inodesUsedPercent, health }: Disk) {
  const inodes = inodesUsedPercent ?? 0;
  const fill = health?.failing ? 'Failing' : inodes >= 80 ? `Inodes ${share(inodes)} used` : free(used, total);
  const load = (busy ?? 0) >= 1 ? `${share(busy!)} busy` : null;
  const use = diskUse(readRate, writeRate);
  return {
    fill,
    activity: !load ? use : use === 'Idle' ? load : `${use}, ${load}`,
    /** One line, where there are many disks: how busy in place of how fast, where that is known. */
    brief: [fill, typeof busy === 'number' ? load : use !== 'Idle' && use].filter(Boolean).join(', '),
  };
}

type Fact = { name: string; value: string; second?: string };

/** The health of a disk in one row, for the list of all disks. */
export function healthRow({ health }: Disk): { value: string; second: string } {
  if (!health) return { value: 'Not known', second: '' };
  const { drives, failing, wearPercent } = health;
  const worn = wearPercent != null && !failing ? `${count(wearPercent)}% worn` : failing && 'copy what you need from it';
  return { value: failing ? 'Failing' : 'No failure reported', second: [...drives, worn].filter(Boolean).join(', ') };
}

/** What the drives below a disk say about themselves. What is not known never looks like good news. */
export function healthFacts(health: DiskHealth | null | undefined, level: number): Fact[] {
  if (!health) {
    const second = level < 8 ? 'Update Pocketop on this machine to see it' : 'The machine does not tell what the drive reports';
    return [{ name: 'State', value: 'Not known', second }];
  }
  const { failing, badSectors, mediaErrors, wearPercent, hours } = health;
  const state: Fact = failing
    ? { name: 'State', value: 'Failing', second: 'Copy what you need from it' }
    : { name: 'State', value: 'No failure reported' };
  return [
    state,
    badSectors != null && { name: 'Bad sectors', value: count(badSectors) },
    mediaErrors != null && { name: 'Data errors', value: count(mediaErrors) },
    wearPercent != null && { name: 'Worn', value: `${count(wearPercent)}%` },
    hours != null && { name: 'In use', value: plural(hours, 'hour') },
  ].filter((fact) => fact !== false);
}

/** The first address of an interface, which is an IPv4 one where there is one. */
export function addressLine(addresses: string[] | null | undefined): string | undefined {
  if (!addresses?.length) return undefined;
  // Where the line wraps, the count goes down as one.
  return addresses.length > 1 ? `${addresses[0]} and\u00a0${addresses.length - 1}\u00a0more` : addresses[0];
}
