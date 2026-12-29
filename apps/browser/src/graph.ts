// The math of the graphs. All are drawn in a box 1000 wide that stretches; strokes keep their width.
import { midnight } from '@pocketop/client/format.ts';

const MINUTE = 60_000;

export type Range = '1h' | '24h' | '7d';

/** `points` is what the history is asked for, `every` how often it is asked again. */
export const RANGES: Record<Range, { span: number; points: number; every: number; words: string; button: string }> = {
  '1h': { span: 60 * MINUTE, points: 60, every: 10_000, words: 'last hour', button: '1 hour' },
  '24h': { span: 1440 * MINUTE, points: 240, every: MINUTE, words: 'last 24 hours', button: '24 hours' },
  '7d': { span: 10_080 * MINUTE, points: 168, every: MINUTE, words: 'last 7 days', button: '7 days' },
};

/** The time between two points, as the agent cuts them. */
export const stepOf = (range: Range): number => Math.ceil(RANGES[range].span / (RANGES[range].points - 1));

/** Line and area of [x, y or null], with a break at every null. */
export function paths(list: readonly (readonly [number, number | null])[], floor: number): { line: string; area: string } {
  let line = '';
  let area = '';
  let from: string | null = null;
  let last = '';
  const close = () => {
    if (from !== null) area += `L${last} ${floor}L${from} ${floor}Z`;
    from = null;
  };
  for (const [x, y] of list) {
    if (y === null) {
      close();
      continue;
    }
    const at = `${x.toFixed(2)} ${y.toFixed(2)}`;
    line += (from === null ? 'M' : 'L') + at;
    area += (from === null ? 'M' : 'L') + at;
    last = x.toFixed(2);
    from ??= last;
  }
  close();
  return { line, area };
}

type Timed = { time: number; value: number };

/** The points with a null where the agent recorded nothing for more than two and a half steps. */
export function broken(points: readonly Timed[], step: number): (Timed | { time: number; value: null })[] {
  return points.flatMap((point, i) => {
    const before = points[i - 1];
    return before && point.time - before.time > step * 2.5 ? [{ time: before.time + step, value: null }, point] : [point];
  });
}

/** The point nearest to a time, or null where none is within a step of it. */
export function nearest<T extends { time: number }>(points: readonly T[], time: number, step: number): T | null {
  let best: T | null = null;
  for (const point of points) if (!best || Math.abs(point.time - time) < Math.abs(best.time - time)) best = point;
  return best && Math.abs(best.time - time) <= step ? best : null;
}

/** The moment of the value nearest to a share of the axis: a whole step, or now. */
export function snap(share: number, to: number, span: number, step: number): number {
  const time = to - span + Math.min(1, Math.max(0, share)) * span;
  return to - time < step / 2 ? to : Math.round(time / step) * step;
}

const STEPS: Record<Range, number[]> = { '1h': [10, 20, 30], '24h': [180, 240, 360, 720], '7d': [1440, 2880] };

/** Where the clock times stand on an axis of `width` pixels, in the time of this computer. */
export function ticks(range: Range, to: number, width: number): { share: number; time: number }[] {
  const { span } = RANGES[range];
  const from = to - span;
  const steps = STEPS[range];
  const step = steps.find((minutes) => ((minutes * MINUTE) / span) * width >= 56) ?? steps.at(-1)!;
  const out: { share: number; time: number }[] = [];
  const at = new Date(midnight(from));
  // By the local clock, so that the times stay whole hours when summer time begins or ends.
  for (; at.getTime() < to; step >= 1440 ? at.setDate(at.getDate() + step / 1440) : at.setMinutes(at.getMinutes() + step)) {
    const time = at.getTime();
    const share = (time - from) / span;
    // No room, or "Now" stands there.
    if (share * width >= 20 && (1 - share) * width >= 48) out.push({ share, time });
  }
  return out;
}
