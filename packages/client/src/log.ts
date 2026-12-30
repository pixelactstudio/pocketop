// The lines of a log as a screen shows them: numbered so that a list can tell them apart, counted by
// minute for the map, and by who wrote them.
import type { LogLine, LogMinute } from '@pocketop/protocol';

export type Numbered = LogLine & { id: number };

/** More than anyone scrolls through, and few enough to stay smooth. */
export const MOST_LINES = 5000;

let last = 0;

export const numbered = (lines: LogLine[]): Numbered[] => lines.map((line) => ({ ...line, id: ++last }));

/** One entry for each of `count` minutes from `from` on. Minutes without lines are zeros. */
export function minutesOf(minutes: LogMinute[], from: number, count: number): LogMinute[] {
  const known = new Map(minutes.map((minute) => [minute.time, minute]));
  const start = Math.floor(from / 60_000) * 60_000;
  return Array.from({ length: count }, (_, index) => {
    const time = start + index * 60_000;
    return known.get(time) ?? { time, lines: 0, warnings: 0, errors: 0 };
  });
}

/** Who wrote how many of these lines, the most first. */
export function bySource(lines: LogLine[]): { source: string; lines: number }[] {
  const counts = new Map<string, number>();
  for (const { source } of lines) counts.set(source, (counts.get(source) ?? 0) + 1);
  return [...counts]
    .map(([source, lines]) => ({ source, lines }))
    .sort((a, b) => b.lines - a.lines || a.source.localeCompare(b.source));
}

export type LogFilter = {
  /** The service or program whose lines are shown. */
  source: string | null;
  severity: 'warning' | 'critical' | null;
  search: string | null;
};

/**
 * What to ask the machine, and which of its lines to keep. It can only pick the lines of a unit, so
 * those of a program are searched for by name and picked here.
 */
export function asked({ source, severity, search }: LogFilter) {
  const service = source?.endsWith('.service') ? source : null;
  const program = service === null ? source : null;
  return {
    query: { service, severity, search: search ?? program },
    keeps: (line: LogLine) => program === null || line.source === program,
  };
}
