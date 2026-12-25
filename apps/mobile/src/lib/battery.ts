import type { Battery, Point } from '@pocketop/protocol';

import type { Gap } from './events.ts';
import type { Dot } from './live.ts';

/** When it is empty or full, or null when nobody knows. */
export function batteryEnd({ state, secondsLeft }: Battery, now: number): number | null {
  const isMoving = state === 'charging' || state === 'discharging';
  return isMoving && secondsLeft !== null && secondsLeft > 0 ? now + secondsLeft * 1000 : null;
}

/** The dashed line from now to empty or full. */
export function batteryLine(battery: Battery, now: number): Dot[] {
  const end = batteryEnd(battery, now);
  if (end === null) return [];
  return [
    { time: now, value: battery.percent },
    { time: end, value: battery.state === 'charging' ? 100 : 0 },
  ];
}

/** Since when it is charged or runs down, from `battery.discharging`. Null when that began earlier. */
export function batterySince(discharging: Point[], isDischarging: boolean): number | null {
  const isOther = ({ average }: Point) => average >= 0.5 !== isDischarging;
  const index = discharging.findLastIndex(isOther);
  return index < 0 ? null : (discharging[index + 1]?.time ?? null);
}

/** How long it ran on battery and how long it was charged, in milliseconds. */
export function batteryTimes(
  discharging: Point[],
  percent: Point[],
  step: number,
): { onBattery: number; charging: number } {
  const levels = new Map(percent.map(({ time, average }) => [time, average]));
  let [onBattery, charging] = [0, 0];
  for (const { time, average } of discharging) {
    onBattery += average * step;
    // Full and plugged in is neither.
    if ((levels.get(time) ?? 100) < 99.5) charging += (1 - average) * step;
  }
  return { onBattery, charging };
}

/** The latest time without records in which the machine slept, for "Asleep 23:10 to 06:00". */
export function lastSleep(gaps: Gap[]): Gap | null {
  return gaps.findLast(({ why }) => why === 'asleep') ?? null;
}
