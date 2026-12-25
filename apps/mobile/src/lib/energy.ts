// kWh from watts. Only what the machine measures: its processor and its graphics cards.
import type { Metric, Point, Series } from '@pocketop/protocol';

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

/** What it comes to in a whole day, from a part of a month. */
export function averagePerDay(kwh: number, from: number, to: number): number {
  return to > from ? (kwh / (to - from)) * 86_400_000 : 0;
}
