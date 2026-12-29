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

/** The usual time between two points, so that a longer one reads as a gap. */
export function usualStep(times: readonly number[]): number {
  const steps = times.slice(1).map((time, index) => time - times[index]!);
  return steps.sort((a, b) => a - b)[Math.floor(steps.length / 2)] ?? 0;
}

/**
 * The tops of the layers of a whole whose parts are given the largest first, the rest last. The
 * first top is the sum of all, and the last one is the rest alone, at the foot.
 */
export function stack(parts: readonly (readonly (number | null)[])[]): (number | null)[][] {
  const tops: (number | null)[][] = [];
  for (let layer = parts.length - 1; layer >= 0; layer--) {
    const below = tops[0];
    tops.unshift(
      parts[layer]!.map((value, i) => {
        if (value === null || (below && below[i] === null)) return null;
        return value + (below ? below[i]! : 0);
      }),
    );
  }
  return tops;
}
