// kWh from watts. Only what the machine measures: its processor and its graphics cards.
import type { Metric, Point, Series } from '@pocketop/protocol';

import { midnight } from './format.ts';
import { type Live, sum } from './live.ts';
import { YEAR_STEP } from './range.ts';
import { combine } from './series.ts';

export const POWER: Metric[] = ['cpu.watts', 'gpu.watts'];

/** The step to ask `inSteps` for. A day has 96 of them, a month about 3000. */
export const ENERGY_STEP = 15 * 60_000;

/** `step` is the time between the points. The last one can reach beyond now. */
export function kwh(points: Point[], step: number, now: number): number {
  return points.reduce((sum, point) => sum + kwhIn(point, step, now), 0);
}

const kwhIn = ({ time, average }: Point, step: number, now: number): number =>
  (average * Math.max(0, Math.min(step, now - time))) / 3.6e9;

export type Parts = {
  /** Null when it is not measured. */
  processor: number | null;
  graphics: number | null;
  /** Null when neither is, for "Not measured". */
  total: number | null;
};

export function kwhByPart(series: Series[], step: number, now: number): Parts {
  const of = (wanted: Metric) => {
    const some = series.filter(({ metric }) => metric === wanted);
    return some.length > 0 ? kwh(combine(some, 'sum'), step, now) : null;
  };
  const [processor, graphics] = [of('cpu.watts'), of('gpu.watts')];
  const isMeasured = processor !== null || graphics !== null;
  return { processor, graphics, total: isMeasured ? (processor ?? 0) + (graphics ?? 0) : null };
}

/** The power of all measured parts together, for the graph. */
export function allPower(series: Series[]): Point[] {
  return combine(series.filter(({ metric }) => POWER.includes(metric)), 'sum');
}

/**
 * Bars for the graph. `startOf` says to which one a moment belongs: `midnight` for days, `hourOf`
 * or `monthOf`.
 */
export function kwhPer(
  points: Point[],
  step: number,
  now: number,
  startOf: (time: number) => number,
): { time: number; kwh: number }[] {
  const bars = new Map<number, number>();
  for (const point of points) {
    const start = startOf(point.time);
    bars.set(start, (bars.get(start) ?? 0) + kwhIn(point, step, now));
  }
  return [...bars].map(([time, kwh]) => ({ time, kwh })).sort((a, b) => a.time - b.time);
}

export const hourOf = (time: number): number => new Date(time).setMinutes(0, 0, 0);

export function monthOf(time: number): number {
  const date = new Date(time);
  return new Date(date.getFullYear(), date.getMonth(), 1).getTime();
}

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

export type BarsOf = 'Hour' | 'Day' | 'Week' | 'Month' | 'Year';

/**
 * How the energy of a time is drawn: from when the bars go and until when, how close the values are
 * asked for, how long one bar stands for and to which one a moment belongs.
 */
export function energyBars(of: BarsOf, now: number) {
  switch (of) {
    case 'Hour':
      return { from: now - HOUR, step: 60_000, lasting: 5 * 60_000, start: (time: number) => Math.floor(time / 300_000) * 300_000, end: now };
    case 'Day':
      return { from: hourOf(now - 23 * HOUR), step: ENERGY_STEP, lasting: HOUR, start: hourOf, end: hourOf(now) + HOUR };
    case 'Week':
    case 'Month':
      return {
        from: midnight(now, of === 'Week' ? -6 : -29),
        step: ENERGY_STEP,
        lasting: DAY,
        start: (time: number) => midnight(time),
        end: midnight(now, 1),
      };
    case 'Year': {
      const date = new Date(monthOf(now));
      const from = new Date(date.getFullYear(), date.getMonth() - 11, 1).getTime();
      const end = new Date(date.getFullYear(), date.getMonth() + 1, 1).getTime();
      return { from, step: YEAR_STEP, lasting: 30 * DAY, start: monthOf, end };
    }
  }
}

/** Watts of the processor and of the graphics cards, null for what is not measured. */
export function wattsByPart({ cpu, gpus }: Live): [processor: number | null, graphics: number | null] {
  const cards = gpus.flatMap((gpu) => (typeof gpu.watts === 'number' ? [gpu.watts] : []));
  return [cpu?.watts ?? null, cards.length ? sum(cards, (card) => card) : null];
}

export const CURRENCIES = ['€', '$', '£', 'CHF', 'kr'];

/** The price of one kWh as typed, also with a comma. Null when it is none. */
export function priceOf(text: string): number | null {
  const value = text.trim().replace(',', '.');
  return /^\d+(\.\d+)?$/.test(value) && Number(value) > 0 && Number(value) < 1e6 ? Number(value) : null;
}

/** What it comes to in a whole day, from a part of a month. */
export function averagePerDay(kwh: number, from: number, to: number): number {
  return to > from ? (kwh / (to - from)) * 86_400_000 : 0;
}
