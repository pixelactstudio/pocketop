// What a rule watches, as numbers: the value now, the scale and the step of its graph, and how often
// a rule about a state would have fired.
import type { Alert, AlertRule, Event, Metric, TimeRange } from '@pocketop/protocol';

import { same, testsOf, unitsOf, WATCHED } from './condition.ts';
import { gaps, ran, type RunState } from './events.ts';
import type { Firing, Track } from './fired.ts';
import { count, diskName, type Scale } from './format.ts';
import { passesOnACrash } from './health.ts';
import type { Live } from './live.ts';
import { batteryName } from './measures.ts';
import { valuesOf, type Value } from './readings.ts';
import { nowText } from './sentence.ts';
import { niceTop } from './series.ts';

/** The last so much time, seen from this moment. */
export function lately(ms: number): TimeRange {
  const to = Date.now();
  return { from: to - ms, to };
}

/** For these the lowest value is the one nearest to trouble. */
export const isLeast = (what: string): boolean =>
  ['disk.free_bytes', 'battery.percent', 'battery.health_percent'].includes(what);

/** The value of one thing now, or else of the one nearest to trouble: the fullest disk, the least free. */
export function nowOf(live: Live, what: string, which: string): Value | null {
  const least = isLeast(what);
  return valuesOf(live, what)
    .filter(({ name }) => !which || same(name, which))
    .reduce<Value | null>(
      (best, one) => (!best || (least ? one.value < best.value : one.value > best.value) ? one : best),
      null,
    );
}

/** A value in the words of the agent, such as `92%` of `92% used`. */
const AMOUNT = /^-?\d+(?:\.\d+)?(?:%| °C| W| rpm| [KMGT]?B(?:\/s)?)?/;

/**
 * The text of an alert that fires, with the value as it is now: the agent keeps the one from when it
 * began. Only for a rule on one number without a text of its own, else the text of the agent stays.
 */
export function presentText(
  { subject, message }: Pick<Alert, 'subject' | 'message'>,
  rule: AlertRule | null | undefined,
  live: Live,
  scale: Scale,
): string {
  const condition = rule && rule.settings.message === null ? testsOf(rule.settings.when) : null;
  if (!condition || condition.state || condition.tests.length !== 1) return message;
  const { what } = condition.tests[0]!;
  const found = nowOf(live, what, subject);
  // Without a subject, the fullest disk would stand in for the one that the message names.
  if (!found || (!subject && found.name)) return message;
  const at = message.lastIndexOf(': ');
  const said = message.slice(at + 2);
  const amount = at < 0 ? null : AMOUNT.exec(said);
  if (!amount) return message;
  const value = nowText(what, found.value, scale).replace(/ free$/, '');
  return `${message.slice(0, at + 2)}${value}${said.slice(amount[0].length)}`;
}

/** What stands beside a value in the sheet "What to watch". */
export function optionValue(live: Live, what: string, which: string, scale: Scale): string | undefined {
  const of = (part: number, all: number) => (all > 0 ? `${count(part)} of ${count(all)} now` : undefined);
  switch (what) {
    case 'process stopped':
      return undefined;
    case 'service failed':
      return live.services.length > 0 ? `${count(live.services.filter(({ name, state }) => state === 'failed' && !passesOnACrash(name)).length)} now` : undefined;
    case 'service stopped':
      return of(live.services.filter(({ state }) => state !== 'running').length, live.services.length);
    case 'container stopped':
      return of(live.containers.filter(({ running }) => !running).length, live.containers.length);
  }
  const found = nowOf(live, what, which);
  if (!found) return undefined;
  if (what === 'fan.rpm') return `${count(found.value)} a minute`;
  return nowText(what, found.value, scale).replace(/ free$/, '');
}

const UNIT_WORDS: Record<string, string> = {
  'disk.free_bytes': 'free',
  'disk.read_rate': 'read',
  'disk.write_rate': 'written',
  'disk.busy_percent': 'busy',
  'disk.inodes_used_percent': 'of inodes',
  'disk.wear_percent': 'worn',
  'network.down_rate': 'down',
  'network.up_rate': 'up',
};

/** Behind the large number of an alert: `91% used`. */
export const unitWord = (what: string): string => UNIT_WORDS[what] ?? (what.endsWith('used_percent') ? 'used' : '');

/** Whether a rule is about how much room a disk has, not about its other numbers. */
export const isRoom = (what: string): boolean => what === 'disk.used_percent' || what === 'disk.free_bytes';

/** Such as `Disk` or `Sensor`, before the name of the thing in the facts of an alert. */
export function thingLabel(what: string): string | null {
  const thing = WATCHED.find(({ name }) => name === what)?.thing;
  return thing ? thing.charAt(0).toUpperCase() + thing.slice(1) : null;
}

/** The name of a graph of the last day: `Temperature`, `Disk /`, `Memory`. */
export function laneName(what: string, name: string): string {
  if (what.startsWith('temperature.')) return 'Temperature';
  if (what.startsWith('disk.')) return name ? diskName(name) : 'Disk';
  if (what.startsWith('battery.')) return batteryName(name) || 'Battery';
  return name || (WATCHED.find((watched) => watched.name === what)?.area ?? what);
}

export type Bounds = { bottom: number; top: number };

/**
 * The lower and the upper line of the graph of a rule, with room for the limit. The limit always
 * lies between them.
 */
export function boundsOf(what: string, values: number[], limit: number | null): Bounds {
  let low = limit ?? Infinity;
  let high = limit ?? 0;
  for (const value of values) {
    low = Math.min(low, value);
    high = Math.max(high, value);
  }
  if (!Number.isFinite(low)) low = 0;
  // A condition that is text can name a limit below zero.
  const floor = Math.min(0, low);
  if (what.endsWith('percent') && high <= 100) {
    return { bottom: low - 4 >= 80 ? 80 : low - 4 >= 50 ? 50 : floor, top: 100 };
  }
  if (what.endsWith('celsius')) {
    return { bottom: Math.floor((low - 5) / 10) * 10, top: Math.ceil((high + 5) / 10) * 10 };
  }
  return { bottom: floor, top: niceTop(high * 1.1, unitsOf(what).length > 0 ? 1024 : 10) };
}

/** The smallest change of a limit by a finger. */
export function stepOf(what: string, top: number): number {
  if (what === 'cpu.load') return 0.1;
  if (what.endsWith('rpm')) return 10;
  return unitsOf(what).length > 0 ? niceTop(top / 200, 1024) : 1;
}

/** A limit in the unit that was chosen, as somebody would type it: 10737418240 in GB is `10`. */
export function typedNumber(what: string, value: number, unit: string): string {
  const factor = 1024 ** Math.max(0, unitsOf(what).indexOf(unit));
  return String(Number((value / factor).toFixed(factor > 1 || what === 'cpu.load' ? 1 : 0)));
}

const NAMED = String.raw`(?:\[(?:"[^"]*"|'[^']*')\])?`;
const FIRST_NUMBER = new RegExp(
  String.raw`^(\s*\w+${NAMED}\.\w+${NAMED}\s*[<>]=?\s*)(-?\d+(?:\.\d+)?)(\s*([A-Za-z%°/]*))`,
);

/**
 * The condition as text with another limit. Only the number of the first part changes, everything
 * else stays as it was typed.
 */
export function withLimit(when: string, value: number): string {
  const what = testsOf(when)?.tests[0]?.what;
  if (!what) return when;
  return when.replace(FIRST_NUMBER, (_, before: string, _number, after: string, written: string) => {
    const unit = written.replace(/\/s$/, '');
    return `${before}${typedNumber(what, value, unit)}${after}`;
  });
}

/** The line of one thing, such as the one that is drawn. */
export function pointsOf({ times, values }: Track): { time: number; value: number }[] {
  return times.flatMap((time, index) => {
    const value = values[0]![index] ?? null;
    return value === null ? [] : [{ time, value }];
  });
}

/** As many points as a graph can draw. What stands out stays: the highest, or with `least` the lowest. */
export function thin<T extends { value: number }>(points: T[], most: number, least: boolean): T[] {
  if (points.length <= most) return points;
  const size = Math.ceil(points.length / most);
  const result: T[] = [];
  for (let from = 0; from < points.length; from += size) {
    let best = points[from]!;
    for (let index = from + 1; index < Math.min(points.length, from + size); index++) {
      const one = points[index]!;
      if (least ? one.value < best.value : one.value > best.value) best = one;
    }
    result.push(best);
  }
  return result;
}

/** The thing that came nearest: the one with the highest value, or with `least` the lowest. */
export function nearestTrack(tracks: Track[], least: boolean): Track | null {
  let best: Track | null = null;
  let extreme = least ? Infinity : -Infinity;
  for (const track of tracks) {
    for (const value of track.values[0] ?? []) {
      if (value !== null && (least ? value < extreme : value > extreme)) {
        extreme = value;
        best = track;
      }
    }
  }
  return best ?? tracks[0] ?? null;
}

/**
 * The metric of a condition on a value, or null when the history has no numbers for a graph of it.
 * That a disk is failing is recorded, but only as true or not.
 */
export const metricOf = (what: string): Metric | null =>
  what.includes(' ') || what.startsWith('process.') || what === 'disk.failing' ? null : (what as Metric);

/**
 * How often a rule about a service or a container that failed or stopped would have fired, from
 * their starts and stops. `now` says what one does at the end of the range.
 */
export function stateFirings(
  events: Event[],
  { state, which }: { state: string; which: string },
  lasting: number,
  range: TimeRange,
  now: (name: string) => RunState,
): Firing[] {
  const [kind, wanted] = state.split(' ') as [string, string];
  const bad: RunState[] = wanted === 'failed' ? ['failed'] : ['stopped', 'failed'];
  const known = [...new Set(events.filter((event) => event.kind === kind).map(({ subject }) => subject))];
  const names = which ? [known.find((name) => same(name, which)) ?? which] : known;
  const breaks = gaps(events);
  return names
    .flatMap((name) => {
      const times: { from: number; to: number }[] = [];
      for (const { from, to, state } of ran(events, name, range, now(name), breaks).parts) {
        if (!bad.includes(state)) continue;
        const last = times.at(-1);
        if (last && last.to === from) last.to = to;
        else times.push({ from, to });
      }
      return times
        .filter(({ from, to }) => to - from >= lasting)
        .map(({ from, to }) => ({ name, from, to, isOver: to < range.to }));
    })
    .sort((a, b) => a.from - b.from);
}
