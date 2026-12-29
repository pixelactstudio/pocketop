// The pages that look back: which stretch of time they show, what was recorded of the processes, and
// how the days of a year are coloured.
import type { EventKind, Metric, Point, Process, ProcessesAt, Series, TimeRange } from '@pocketop/protocol';

import { midnight } from './format.ts';
import { combine } from './series.ts';

export const PAST_SPANS = ['Day', 'Week', 'Month', 'Year'] as const;
export type PastSpan = (typeof PAST_SPANS)[number];

const DAY = 86_400_000;
export const SPAN_MS: Record<PastSpan, number> = { Day: DAY, Week: 7 * DAY, Month: 30 * DAY, Year: 365 * DAY };

/** `end` is null for the stretch that ends now. */
export function windowOf(span: PastSpan, end: number | null, now: number): TimeRange {
  const to = end ?? now;
  return { from: to - SPAN_MS[span], to };
}

/** The end after going one stretch earlier (-1) or later (1). Null when that reaches now. */
export function shifted(span: PastSpan, end: number | null, by: 1 | -1, now: number): number | null {
  const next = (end ?? now) + by * SPAN_MS[span];
  return next >= now ? null : next;
}

/** A link to a moment shows the last 24 hours, or else the day that the moment is in. */
export function opensAt(time: number, now: number): number | null {
  if (time > now - DAY) return null;
  return midnight(time, 1);
}

/** What was recorded of the processes, in the form of those that run now. */
export function asProcesses({ range, processes }: ProcessesAt): Process[] {
  const length = Math.max(1, range.to - range.from);
  const perSecond = (bytes: number) => (bytes / length) * 1000;
  return processes.map((one) => ({
    pid: one.pid,
    parent: one.parent,
    name: one.name,
    command: one.command,
    user: one.user,
    service: one.service,
    container: one.container,
    cpu: (one.cpuMs / length) * 100,
    memory: one.memory,
    readRate: perSecond(one.readBytes),
    writeRate: perSecond(one.writtenBytes),
    downRate: perSecond(one.downBytes),
    upRate: perSecond(one.upBytes),
    started: one.started,
  }));
}

/** `8.4 down, 1.9 MB/s up` cut apart, so that the two words can have the colours of their lines. */
export function inColors(text: string, [first, second]: readonly [string, string]) {
  const [before = '', rest = ''] = text.split(first);
  const [between = '', after = ''] = rest.split(second);
  return [before, [first, 'accent'], between, [second, 'accentSecond'], after] as const;
}

/** The sign of an event that is only information. */
export const EVENT_ICONS = {
  agent: 'info',
  service: 'service',
  container: 'container',
  port: 'ports',
  alertFiring: 'bell',
  alertResolved: 'done',
  device: 'device',
  action: 'device',
  crash: 'program',
  outOfMemory: 'memory',
} as const satisfies Record<EventKind, string>;

export type Level = 1 | 2 | 3 | 4 | 5;

/** Where the steps of blue begin: the fifths of what was measured, as round numbers. */
export function stepsOf(values: number[]): [number, number, number, number] {
  const sorted = [...values].sort((a, b) => a - b);
  let before = 0;
  return [1, 2, 3, 4].map((fifth) => {
    const found = sorted[Math.floor((sorted.length * fifth) / 5)] ?? 0;
    const round = found > 0 ? Number(found.toPrecision(2)) : 0;
    before = round > before ? round : before + (before > 0 ? before / 10 : 1);
    return before;
  }) as [number, number, number, number];
}

/** From little (1) to much (5). */
export const levelOf = (value: number, steps: readonly number[]): Level =>
  (1 + steps.filter((step) => value >= step).length) as Level;

/** What a look at the past reads. */
export const HISTORY_METRICS: Metric[] = [
  'cpu.used_percent',
  'memory.used_percent',
  'network.down_rate',
  'network.up_rate',
  'disk.read_rate',
  'disk.write_rate',
  'gpu.used_percent',
  'temperature.celsius',
  'battery.percent',
];

export type Curves = Record<'cpu' | 'memory' | 'received' | 'sent' | 'read' | 'written' | 'graphics' | 'heat' | 'battery', Point[]>;

/** One curve for each thing that was measured: traffic is added up, of the others the highest counts. */
export function curvesOf(series: Series[]): Curves {
  const of = (metric: Metric, how: 'sum' | 'max') =>
    combine(
      series.filter((one) => one.metric === metric),
      how,
    );
  return {
    cpu: of('cpu.used_percent', 'max'),
    memory: of('memory.used_percent', 'max'),
    received: of('network.down_rate', 'sum'),
    sent: of('network.up_rate', 'sum'),
    read: of('disk.read_rate', 'sum'),
    written: of('disk.write_rate', 'sum'),
    graphics: of('gpu.used_percent', 'max'),
    heat: of('temperature.celsius', 'max'),
    battery: of('battery.percent', 'max'),
  };
}
