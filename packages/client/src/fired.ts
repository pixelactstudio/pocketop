// How often a rule would have fired, counted from the 1-minute averages. Follows `Active::follow`
// in the agent, so it can only differ by what happened within a minute.
import type { HistoryQuery, Metric, Series, TimeRange } from '@pocketop/protocol';

import { holds, same, type Test, type Tests } from './condition.ts';

export const MINUTE = 60_000;
/** The agent gives a phone no more points at once. */
const MOST_POINTS = 500;
/** It works on a few requests of one client at the same time. */
const AT_ONCE = 3;

/**
 * History with exactly this step, however long the range is. For 7 days in minutes these are 21
 * requests. The first and the last step can be incomplete.
 */
export async function inSteps(
  history: (query: HistoryQuery) => Promise<Series[]>,
  metrics: Metric[],
  range: TimeRange,
  step: number,
): Promise<Series[]> {
  const ranges: TimeRange[] = [];
  const long = (MOST_POINTS - 1) * step;
  for (let from = Math.floor(range.from / step) * step; from < range.to; from += long) {
    ranges.push({ from, to: Math.min(from + long, Math.ceil(range.to / step) * step) });
  }
  const answers: Series[][] = [];
  let next = 0;
  const work = async () => {
    for (let index = next++; index < ranges.length; index = next++) {
      const { from, to } = ranges[index]!;
      answers[index] = await history({ range: { from, to }, points: (to - from) / step + 1, metrics });
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, work));

  const joined = new Map<string, Series>();
  for (const { metric, label, points } of answers.flat()) {
    const key = `${metric}\n${label}`;
    const before = joined.get(key);
    if (before) before.points.push(...points);
    else joined.set(key, { metric, label, points: [...points] });
  }
  return [...joined.values()];
}

/** One thing over time, with a value for each part of the condition. */
export type Track = { name: string; times: number[]; values: (number | null)[][] };

/** The metrics to ask for. Null when the history has no numbers for this condition. */
export function metricsOf({ tests, state }: Tests): Metric[] | null {
  const names = [...new Set(tests.map(({ what }) => what))];
  if (state || names.some((name) => name.startsWith('process.'))) return null;
  return names as Metric[];
}

/**
 * Puts the averages in order, once for each condition. The limits are not part of it, so they can
 * change with every step of a finger.
 */
export function tracksOf({ tests, which }: Tests, except: string[], series: Series[]): Track[] {
  const all = tests.map(({ what }) => series.filter(({ metric }) => metric === what));
  const named = all.find((some) => some.some(({ label }) => label)) ?? all[0] ?? [];
  const names = named
    .map(({ label }) => label)
    .filter((name) => (!which || same(name, which)) && !except.some((left) => same(left, name)));
  return [...new Set(names)].map((name) => {
    const own = all.map((some) => some.find(({ label }) => label === name || label === ''));
    const times = own[0]?.points.map(({ time }) => time) ?? [];
    const values = own.map((one, index) => {
      if (index === 0) return one?.points.map(({ average }) => average) ?? [];
      const found = new Map(one?.points.map(({ time, average }) => [time, average]));
      return times.map((time) => found.get(time) ?? null);
    });
    return { name, times, values };
  });
}

export type Firing = {
  name: string;
  /** Since when the condition held. */
  from: number;
  /** When the alert was over. The end of the records when it would still fire. */
  to: number;
  isOver: boolean;
};

/** The lowest and highest value of one curve, found once however often a limit moves. */
const extremes = new WeakMap<(number | null)[], [number, number]>();

/** Whether any value could pass the test. A thing that never does cannot fire. */
function reaches(test: Test, values: (number | null)[]): boolean {
  let found = extremes.get(values);
  if (!found) {
    found = [Infinity, -Infinity];
    for (const value of values) {
      if (value === null) continue;
      if (value < found[0]) found[0] = value;
      if (value > found[1]) found[1] = value;
    }
    extremes.set(values, found);
  }
  return holds(test, found[test.compare.startsWith('>') ? 1 : 0]);
}

/** Each time an alert would have fired. `lasting` is the time that the condition has to hold. */
export function wouldHaveFired(tracks: Track[], tests: Test[], lasting: number): Firing[] {
  const firings: Firing[] = [];
  const dip = Math.min(lasting / 10, 5 * MINUTE);
  const end = Math.min(Math.max(lasting, MINUTE), 5 * MINUTE);
  for (const { name, times, values } of tracks) {
    if (!tests.every((test, part) => reaches(test, values[part]!))) continue;
    let held = 0;
    let away = 0;
    let isHeld = false;
    let from: number | null = null;
    for (let index = 0; index < times.length; index++) {
      const time = times[index]!;
      const passed = index === 0 ? MINUTE : time - times[index - 1]!;
      // After a break, such as standby, it has to hold for the whole time again.
      const isBreak = passed > 3 * MINUTE;
      if (isBreak) isHeld = false;
      const step = isBreak ? 0 : passed;
      let isTrue = tests.length > 0;
      for (let part = 0; part < tests.length && isTrue; part++) {
        const value = values[part]![index] ?? null;
        isTrue = value !== null && holds(tests[part]!, value);
      }
      if (isTrue) {
        away = 0;
        // A point stands for the minute that follows its time.
        held = isHeld ? held + step : MINUTE;
        isHeld = true;
        if (from === null && held >= lasting) from = time + MINUTE - held;
      } else {
        away += step;
        if (from !== null) {
          if (away >= end) {
            firings.push({ name, from, to: time + MINUTE, isOver: true });
            from = null;
            isHeld = false;
          }
        } else if (away > dip) isHeld = false;
      }
    }
    if (from !== null) firings.push({ name, from, to: times.at(-1)! + MINUTE, isOver: false });
  }
  return firings.sort((a, b) => a.from - b.from);
}
