import type { LogMinute } from '@pocketop/protocol';

/** Which lines the graph of the log counts. */
export type Level = 'all' | 'warning' | 'critical';

export type Bar = { time: number; value: number; errors: number };

/** One bar for each `step` from `from` to `to`. A warning count includes the errors, as the list does. */
export function barsOf(minutes: LogMinute[], from: number, to: number, step: number, level: Level): Bar[] {
  const bars = Array.from({ length: Math.round((to - from) / step) }, (_, i) => ({ time: from + i * step, value: 0, errors: 0 }));
  for (const minute of minutes) {
    const bar = bars[Math.floor((minute.time - from) / step)];
    if (!bar) continue;
    bar.value += level === 'critical' ? minute.errors : level === 'warning' ? minute.warnings + minute.errors : minute.lines;
    bar.errors += minute.errors;
  }
  return bars;
}
