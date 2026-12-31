// What the pages of the history add up and put into words.
import type { State } from '@pocketop/client/connection.ts';
import { hourOf } from '@pocketop/client/energy.ts';
import { clock, heat, midnight, plural, power, type Scale, share, speed } from '@pocketop/client/format.ts';
import type { IconName } from '@pocketop/client/icons.ts';
import type { By } from '@pocketop/client/measures.ts';
import type { Curves } from '@pocketop/client/past.ts';
import { summary } from '@pocketop/client/range.ts';
import { thingKey } from '@pocketop/client/said.ts';
import type { Event, Point, TimeRange } from '@pocketop/protocol';

const DAY = 86_400_000;

/** From when the night watch was opened until now, by the clock of the machine, however long that is. */
export const sinceOpened = (opened: number, now: number, ahead: number | null): TimeRange => ({
  from: opened + (ahead ?? 0),
  to: now + (ahead ?? 0) + 60_000,
});

/**
 * What runs now, from a reading that came after `opened` with the processes watched. Null until
 * then: the list from before the watch is old.
 */
export function runningNow({ live, recent }: Pick<State, 'live' | 'recent'>, opened: number): ReadonlySet<string> | null {
  if (!recent.at(-1)?.watched.processes || live.time <= opened || live.processes.length === 0) return null;
  return new Set(live.processes.map((one) => `${one.pid} ${one.started}`));
}

/** The end after one stretch earlier (-1) or later (1). Null when that reaches now. */
export function stepped(end: number | null, by: 1 | -1, span: number, now: number): number | null {
  const next = (end ?? now) + by * span;
  return next >= now ? null : next;
}

/**
 * What happened more than once about the same thing, the most often first. The events come newest
 * first, and so do those of each group. That an alert ended only repeats that it fired.
 */
export function again(events: readonly Event[]): [Event, ...Event[]][] {
  const found = new Map<string, [Event, ...Event[]]>();
  for (const event of events) {
    const { kind, subject, about, message } = event;
    if (kind === 'alertResolved') continue;
    // Numbers differ from time to time, such as how long nothing was recorded.
    const what = kind === 'alertFiring' ? thingKey({ subject: about ?? '', message }) : message.replace(/\d+/g, '#');
    const key = JSON.stringify([kind, subject, what]);
    const before = found.get(key);
    if (before) before.push(event);
    else found.set(key, [event]);
  }
  return [...found.values()].filter((list) => list.length > 1).sort((a, b) => b.length - a.length || b[0].time - a[0].time);
}

/** A port for this machine alone. One that others can reach is worth a line of its own. */
const LOCAL_PORT = /^(.+) (opened|closed) (\w+ port \d+)(?: to this machine)?$/;
/** So many of them in a row become one event. */
const MANY = 4;

/**
 * Makes one event of the ports that a program opened and closed one after the other on a day, as
 * some do all the time. The events come newest first.
 */
export function folded(events: readonly Event[]): Event[] {
  const found: Event[] = [];
  const portOf = ({ kind, message }: Event) => (kind === 'port' ? LOCAL_PORT.exec(message) : null);
  for (let i = 0; i < events.length; ) {
    const first = events[i]!;
    const who = portOf(first)?.[1];
    const isAlike = (event: Event) => portOf(event)?.[1] === who && midnight(event.time) === midnight(first.time);
    let end = i + 1;
    while (who && end < events.length && isAlike(events[end]!)) end++;
    const run = events.slice(i, end);
    if (run.length < MANY) {
      found.push(first);
      i++;
      continue;
    }
    const did = [...new Set(run.map((event) => portOf(event)![2]))].sort((a, b) => b!.localeCompare(a!)).join(' and ');
    const ports = new Set(run.map((event) => portOf(event)![3])).size;
    found.push({ ...first, message: `${who} ${did} ${plural(ports, 'port')}, ${clock(run.at(-1)!.time)} to ${clock(first.time)}` });
    i = end;
  }
  return found;
}

/** Where each hour, day or week of a range begins, so that bars also stand where nothing was. */
export function startsOf(range: TimeRange, step: number): number[] {
  const starts: number[] = [];
  // Days by the calendar, so that they stay whole when summer time begins or ends.
  const days = step / DAY;
  const next = (start: number) => (days >= 1 ? midnight(start, days) : start + step);
  for (let start = days >= 1 ? midnight(range.from) : hourOf(range.from); start <= range.to; start = next(start)) starts.push(start);
  return starts;
}

/** How many events each hour, day or week of a range has, for bars. */
export function perStep(events: readonly Event[], range: TimeRange, step: number): Point[] {
  const starts = startsOf(range, step);
  const counts = starts.map(() => 0);
  for (const { time } of events) {
    const at = starts.findLastIndex((start) => start <= time);
    if (at >= 0 && time <= range.to) counts[at]!++;
  }
  return starts.map((time, i) => ({ time, average: counts[i]!, peak: counts[i]! }));
}

/** The page that an event is about, apart from its moment. */
export type Thing =
  /** `name` is the rule, and `since` the time by which the alert's page finds it, firing or over. */
  | { page: 'alert'; name: string; subject: string; since: number }
  | { page: 'service' | 'container' | 'ports'; name: string };

export function leadsTo({ kind, subject, about, time }: Event): Thing | null {
  if (kind === 'alertFiring' || kind === 'alertResolved') return { page: 'alert', name: subject, subject: about ?? '', since: time };
  if (kind === 'service' || kind === 'container') return { page: kind, name: subject };
  return kind === 'port' ? { page: 'ports', name: subject } : null;
}

export type Peak = {
  /** Such as "CPU". */
  name: string;
  icon: IconName;
  value: string;
  time: number;
  /** To ask who it was. Missing where the programs are not recorded for it. */
  by?: By;
};

/** The highest value of each measurement, those that were never above zero left out. */
export function peaksOf(curves: Curves, watts: Point[] = [], scale: Scale = 'C'): Peak[] {
  const all: (Omit<Peak, 'value' | 'time'> & { points: Point[]; words: (value: number) => string })[] = [
    { name: 'CPU', icon: 'processor', points: curves.cpu, words: share, by: 'cpu' },
    { name: 'Memory', icon: 'memory', points: curves.memory, words: share, by: 'memory' },
    { name: 'Received', icon: 'network', points: curves.received, words: speed, by: 'network' },
    { name: 'Sent', icon: 'network', points: curves.sent, words: speed, by: 'network' },
    { name: 'Read', icon: 'disk', points: curves.read, words: speed, by: 'disk' },
    { name: 'Written', icon: 'disk', points: curves.written, words: speed, by: 'disk' },
    { name: 'Graphics card', icon: 'graphics', points: curves.graphics, words: share },
    { name: 'Temperature', icon: 'heat', points: curves.heat, words: (value) => heat(value, scale) },
    { name: 'Power', icon: 'power', points: watts, words: power },
  ];
  return all.flatMap(({ points, words, ...of }) => {
    const top = summary(points);
    return top && top.peak > 0 ? [{ ...of, value: words(top.peak), time: top.at }] : [];
  });
}
