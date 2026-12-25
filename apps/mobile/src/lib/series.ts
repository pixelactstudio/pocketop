import type { Point, Series } from '@pocketop/protocol';

const HOUR = 3_600_000;

export const RANGES = [
  { name: 'Hour', ms: HOUR },
  { name: 'Day', ms: 24 * HOUR },
  { name: 'Week', ms: 7 * 24 * HOUR },
  { name: 'Month', ms: 30 * 24 * HOUR },
  { name: 'Year', ms: 365 * 24 * HOUR },
] as const;

/**
 * One line out of several with the same metric, such as one per network interface. The peaks of
 * a sum can come from different moments, so it is an upper limit then.
 */
export function combine(series: Series[], how: 'sum' | 'max'): Point[] {
  if (series.length <= 1) return series[0]?.points ?? [];
  const points = new Map<number, Point>();
  for (const { points: more } of series) {
    for (const { time, average, peak } of more) {
      const point = points.get(time);
      if (!point) points.set(time, { time, average, peak });
      else if (how === 'sum') {
        point.average += average;
        point.peak += peak;
      } else {
        point.average = Math.max(point.average, average);
        point.peak = Math.max(point.peak, peak);
      }
    }
  }
  return [...points.values()].sort((a, b) => a.time - b.time);
}

/** A round number above the value for the top of a chart: 1, 2, 2.5 or 5 times a power of `base`. */
export function niceTop(value: number, base: 10 | 1024): number {
  if (value <= 0) return 1;
  let unit = base ** Math.floor(Math.log(value) / Math.log(base));
  if (base === 1024) while (unit * 10 <= value) unit *= 10;
  return unit * ([1, 2, 2.5, 5, 10].find((factor) => unit * factor >= value) ?? 10);
}
