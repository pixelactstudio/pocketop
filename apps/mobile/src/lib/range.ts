// What the points of a time say together: averages, peaks, busiest moments, days of a year, energy.
import type { Point, Series, Temperature } from '@pocketop/protocol';

import { midnight } from './format.ts';

const HOUR = 3_600_000;

export type Summary = { average: number; peak: number; at: number };

/** Null without any points. */
export function summary(points: Point[]): Summary | null {
  let sum = 0;
  let best: Point | null = null;
  for (const point of points) {
    sum += point.average;
    if (!best || point.peak > best.peak) best = point;
  }
  return best && { average: sum / points.length, peak: best.peak, at: best.time };
}

/** "Highest today, 92% at 03:12". Today begins at midnight on this phone. */
export function highestToday(points: Point[], now: number): Summary | null {
  const start = midnight(now);
  return summary(points.filter(({ time }) => time >= start));
}

export type What = 'cpu' | 'received' | 'sent' | 'read' | 'written' | 'graphics';
export type Moment = { what: What; value: number; time: number };

/**
 * The highest value of each kind. Of both directions of the network, and of reading and writing,
 * only the higher one. Who it was is known by `processesAt`.
 */
export function busiestMoments(curves: Partial<Record<What, Point[]>>): Moment[] {
  const best = (...kinds: What[]): Moment[] => {
    const found = kinds.flatMap((what) => {
      const top = summary(curves[what] ?? []);
      return top && top.peak > 0 ? [{ what, value: top.peak, time: top.at }] : [];
    });
    return found.sort((a, b) => b.value - a.value).slice(0, 1);
  };
  return [...best('cpu'), ...best('received', 'sent'), ...best('read', 'written'), ...best('graphics')];
}

export type Sensor = Temperature & {
  /** The highest value of the range, or the one now when nothing was recorded. */
  highest: number;
  /** How far that was from the limit. Null when the sensor has none. */
  left: number | null;
  /** When it was closest. */
  at: number | null;
};

/** Sensors with the one first that came nearest to its limit. Those without a limit come last. */
export function nearestToLimit(sensors: Temperature[], recorded: Series[]): Sensor[] {
  return sensors
    .map((sensor) => {
      const points = recorded.find(({ metric, label }) => metric === 'temperature.celsius' && label === sensor.label);
      const top = summary(points?.points ?? []);
      const isNow = !top || sensor.celsius >= top.peak;
      const highest = isNow ? sensor.celsius : top.peak;
      const left = sensor.critical === null ? null : sensor.critical - highest;
      return { ...sensor, highest, left, at: isNow ? null : top.at };
    })
    .sort((a, b) => (a.left ?? Infinity) - (b.left ?? Infinity) || b.highest - a.highest);
}

/** The step to ask `inSteps` for a year. A phone gets it with nine requests. */
export const YEAR_STEP = 2 * HOUR;

export type Day = { time: number; value: number | null };

/**
 * One value for each day from `from` to `to`, in the days of this phone. With `sum`, a rate becomes
 * an amount: bytes per second become bytes, and watts become watt seconds. A step that lies in two
 * days counts for the one it begins in.
 */
export function daysOf(
  points: Point[],
  range: { from: number; to: number },
  how: 'average' | 'sum',
  step = YEAR_STEP,
): Day[] {
  const sums = new Map<number, { sum: number; count: number }>();
  for (const { time, average } of points) {
    const day = midnight(time);
    const before = sums.get(day) ?? { sum: 0, count: 0 };
    sums.set(day, { sum: before.sum + average, count: before.count + 1 });
  }
  const days: Day[] = [];
  for (let day = midnight(range.from); day < range.to; day = midnight(day, 1)) {
    const found = sums.get(day);
    const value = found && (how === 'sum' ? (found.sum * step) / 1000 : found.sum / found.count);
    days.push({ time: day, value: value ?? null });
  }
  return days;
}

/** The average of the days that were recorded, such as for one month. */
export function averageOf(days: Day[]): number | null {
  const values = days.flatMap(({ value }) => (value === null ? [] : [value]));
  return values.length > 0 ? values.reduce((sum, value) => sum + value, 0) / values.length : null;
}

export type YearFacts = {
  busiest: Day | null;
  quietest: Day | null;
  /** First and last day of each time without records. Before the first record there is none. */
  off: { from: number; to: number }[];
};

export function factsOf(days: Day[], now: number): YearFacts {
  const today = midnight(now);
  const first = days.findIndex(({ value }) => value !== null);
  const known = first < 0 ? [] : days.slice(first).filter(({ time }) => time <= today);
  // The first day and today are not whole, so they would often be the quietest.
  const whole = known.slice(1).filter(({ time, value }) => value !== null && time < today);
  const ranked = whole.sort((a, b) => b.value! - a.value! || a.time - b.time);
  const off: YearFacts['off'] = [];
  known.forEach(({ time, value }, index) => {
    if (value !== null) return;
    if (index > 0 && known[index - 1]!.value === null) off.at(-1)!.to = time;
    else off.push({ from: time, to: time });
  });
  return { busiest: ranked[0] ?? null, quietest: ranked.length > 1 ? ranked.at(-1)! : null, off };
}
