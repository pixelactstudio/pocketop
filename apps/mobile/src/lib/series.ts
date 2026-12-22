import type { Point, Series, TimeRange } from '@pocketop/protocol';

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

/** Splits where data is missing, for example because the machine was off. */
export function runs(points: Point[]): Point[][] {
  const steps = points.slice(1).map((point, index) => point.time - points[index]!.time);
  const usual = [...steps].sort((a, b) => a - b)[Math.floor(steps.length / 2)] ?? 0;
  const result: Point[][] = [];
  points.forEach((point, index) => {
    if (index === 0 || steps[index - 1]! > usual * 2.5) result.push([]);
    result.at(-1)!.push(point);
  });
  return result;
}

export type Box = { width: number; height: number; range: TimeRange; top: number };

/** SVG paths for the average as a line and the area below it, and for the peaks. */
export function draw(points: Point[], box: Box): { line: string; area: string; peaks: string } {
  const x = (time: number) =>
    round(((time - box.range.from) / (box.range.to - box.range.from)) * box.width);
  const y = (value: number) =>
    round(box.height - Math.min(1, Math.max(0, value / (box.top || 1))) * box.height);
  let line = '';
  let area = '';
  let peaks = '';
  for (const run of runs(points)) {
    const [first, last] = [x(run[0]!.time), x(run.at(-1)!.time)];
    const along = (value: (point: Point) => number) =>
      run.map((point) => `${x(point.time)} ${y(value(point))}`).join('L');
    const average = along((point) => point.average);
    // A single point has no length. A round line cap makes it a dot.
    line += `M${average}${run.length === 1 ? 'h0' : ''}`;
    area += `M${first} ${box.height}L${average}L${last} ${box.height}Z`;
    peaks += `M${first} ${box.height}L${along((point) => point.peak)}L${last} ${box.height}Z`;
  }
  return { line, area, peaks };
}

const round = (value: number) => Math.round(value * 10) / 10;

/** A round number above the value for the top of a chart: 1, 2, 2.5 or 5 times a power of `base`. */
export function niceTop(value: number, base: 10 | 1024): number {
  if (value <= 0) return 1;
  let unit = base ** Math.floor(Math.log(value) / Math.log(base));
  if (base === 1024) while (unit * 10 <= value) unit *= 10;
  return unit * ([1, 2, 2.5, 5, 10].find((factor) => unit * factor >= value) ?? 10);
}

/** The point closest to a moment. */
export function nearest(points: Point[], time: number): Point | null {
  let best: Point | null = null;
  for (const point of points) {
    if (!best || Math.abs(point.time - time) < Math.abs(best.time - time)) best = point;
  }
  return best;
}
