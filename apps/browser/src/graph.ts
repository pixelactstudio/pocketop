// The math of the graphs. All are drawn in a box 1000 wide that stretches; strokes keep their width.
import { clock, date, dateAndYear, midnight, month, weekday } from '@pocketop/client/format.ts';

const MINUTE = 60_000;

export type Range = '1h' | '24h' | '7d' | '30d' | '1y';

const DAY = 1440 * MINUTE;

/** `points` is what the history is asked for, `every` how often it is asked again. */
export const RANGES: Record<Range, { span: number; points: number; every: number; words: string; button: string }> = {
  '1h': { span: 60 * MINUTE, points: 60, every: 10_000, words: 'last hour', button: '1 hour' },
  '24h': { span: DAY, points: 240, every: MINUTE, words: 'last 24 hours', button: '24 hours' },
  '7d': { span: 7 * DAY, points: 168, every: MINUTE, words: 'last 7 days', button: '7 days' },
  '30d': { span: 30 * DAY, points: 240, every: 10 * MINUTE, words: 'last 30 days', button: '30 days' },
  '1y': { span: 365 * DAY, points: 365, every: 60 * MINUTE, words: 'last year', button: '1 year' },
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

const RANKS = { critical: 0, warning: 1, info: 2 };

/** What is marked within a step of a time, the worst first and then the nearest. */
export const marksAt = <T extends { time: number; severity: keyof typeof RANKS }>(marks: readonly T[], time: number, step: number): T[] =>
  marks
    .filter((mark) => Math.abs(mark.time - time) <= step)
    .sort((a, b) => RANKS[a.severity] - RANKS[b.severity] || Math.abs(a.time - time) - Math.abs(b.time - time));

/** The moment of the value nearest to a share of the axis: a whole step, or now. */
export function snap(share: number, to: number, span: number, step: number): number {
  const time = to - span + Math.min(1, Math.max(0, share)) * span;
  return to - time < step / 2 ? to : Math.round(time / step) * step;
}

type Unit = 'minutes' | 'days' | 'months';

const LENGTH: Record<Unit, number> = { minutes: MINUTE, days: DAY, months: 30 * DAY };

/** The steps that an axis of no more than `most` can have, the smallest first. */
const STEPS: [most: number, unit: Unit, steps: number[]][] = [
  [20 * MINUTE, 'minutes', [1, 2, 5]],
  [2 * 60 * MINUTE, 'minutes', [10, 20, 30]],
  [8 * 60 * MINUTE, 'minutes', [60, 120, 180]],
  [36 * 60 * MINUTE, 'minutes', [180, 240, 360, 720]],
  [10 * DAY, 'days', [1, 2]],
  [45 * DAY, 'days', [2, 5, 7, 10]],
  [Infinity, 'months', [1, 2, 3, 6]],
];

/** Where the times stand on an axis of `width` pixels from `from` to `to`, by the clock of this computer. */
export function axisOf(from: number, to: number, width: number): { share: number; time: number }[] {
  const span = to - from;
  const [, unit, steps] = STEPS.find(([most]) => span <= most)!;
  const step = steps.find((one) => ((one * LENGTH[unit]) / span) * width >= 56) ?? steps.at(-1)!;
  const out: { share: number; time: number }[] = [];
  const at = new Date(midnight(from));
  if (unit === 'months') at.setDate(1);
  // By the local clock, so that the times stay whole hours when summer time begins or ends.
  const onward = () =>
    unit === 'minutes'
      ? at.setMinutes(at.getMinutes() + step)
      : unit === 'days'
        ? at.setDate(at.getDate() + step)
        : at.setMonth(at.getMonth() + step);
  for (; at.getTime() < to; onward()) {
    const time = at.getTime();
    const share = (time - from) / span;
    // No room, or "Now" stands there.
    if (share * width >= 20 && (1 - share) * width >= 48) out.push({ share, time });
  }
  return out;
}

/** The words of a time on an axis of this length: the clock, the weekday, the date or the month. */
export function axisWords(time: number, span: number): string {
  if (span <= 36 * 60 * MINUTE) return clock(time);
  if (span <= 10 * DAY) return weekday(time);
  return span <= 45 * DAY ? date(time) : month(time);
}

/** A time on such an axis, said in full enough to know when. */
export function timeWords(time: number, span: number): string {
  if (span <= 36 * 60 * MINUTE) return clock(time);
  if (span <= 10 * DAY) return `${weekday(time)}, ${clock(time)}`;
  return span <= 45 * DAY ? `${date(time)}, ${clock(time)}` : dateAndYear(time);
}

export const ticks = (range: Range, to: number, width: number): { share: number; time: number }[] =>
  axisOf(to - RANGES[range].span, to, width);
