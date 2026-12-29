// What the tab History reads for a day, a week or a month, and the lanes made of it.
import type { Event, Metric, Point, Series, TimeRange } from '@pocketop/protocol';
import { gapAt, type Gap } from '@pocketop/client/events.ts';
import { heat, share, speed, speeds, type Scale } from '@pocketop/client/format.ts';
import { inColors, type PastSpan } from '@pocketop/client/past.ts';
import { combine, niceTop } from '@pocketop/client/series.ts';

import { nearest, usualStep } from './graphs/path.ts';
import type { LaneData, Said } from './graphs/lanes.tsx';

export type Past = Exclude<PastSpan, 'Year'>;

/** About one value for each point of the screen, and no more than a phone gets at once. */
export const POINTS: Record<Past, number> = { Day: 480, Week: 112, Month: 480 };

export const METRICS: Metric[] = [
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

/** From this step on a value says from when to when it is, and what ran is added up over it. */
export const LONG_STEP = 10 * 60_000;

export type Recorded = { span: Past; live: boolean; range: TimeRange; series: Series[]; events: Event[] };

export type Curves = Record<'cpu' | 'memory' | 'received' | 'sent' | 'read' | 'written' | 'graphics' | 'heat' | 'battery', Point[]>;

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

export const stepOf = (curves: Curves): number => usualStep(curves.cpu.map(({ time }) => time));

export type Lane = 'cpu' | 'memory' | 'network' | 'disks' | 'gpu' | 'heat' | 'battery';

/** A lane for each thing that was measured. In a gap its value is a dash. */
export function lanesOf(curves: Curves, gaps: Gap[], scale: Scale, onOpen: (page: Lane) => void): LaneData[] {
  const step = stepOf(curves);
  const dots = (points: Point[]) => points.map(({ time, average }) => ({ time, value: average }));
  /** The value of a curve at a moment, or null where it has none. */
  const reader = (points: Point[]) => {
    const times = points.map(({ time }) => time);
    return (time: number): number | null => {
      if (times.length === 0 || gapAt(gaps, time)) return null;
      const found = points[nearest(times, time)]!;
      return Math.abs(found.time - time) <= step * 1.5 ? found.average : null;
    };
  };
  const single = (name: string, page: Lane, points: Point[], top: number, words: (value: number) => string): LaneData => {
    const at = reader(points);
    return {
      name,
      points: dots(points),
      top,
      scale: words(top),
      value: (time) => {
        const value = at(time);
        return [value === null ? '–' : words(value)];
      },
      onOpen: () => onOpen(page),
    };
  };
  const pair = (
    name: string,
    page: Lane,
    first: Point[],
    second: Point[],
    names: readonly [string, string],
  ): LaneData => {
    const [one, two] = [reader(first), reader(second)];
    const top = niceTop(Math.max(1024, ...first.map((p) => p.average), ...second.map((p) => p.average)), 1024);
    return {
      name,
      points: dots(first),
      second: dots(second),
      top,
      scale: speed(top),
      value: (time) => {
        const [a, b] = [one(time), two(time)];
        const said: Said = a === null || b === null ? '–' : inColors(speeds(a, b, names), names);
        return [said];
      },
      onOpen: () => onOpen(page),
    };
  };
  const lanes: LaneData[] = [];
  if (curves.cpu.length) lanes.push(single('CPU', 'cpu', curves.cpu, 100, share));
  if (curves.memory.length) lanes.push(single('Memory', 'memory', curves.memory, 100, share));
  if (curves.received.length) lanes.push(pair('Network', 'network', curves.received, curves.sent, ['down', 'up']));
  if (curves.read.length) lanes.push(pair('Disk', 'disks', curves.read, curves.written, ['read', 'written']));
  if (curves.graphics.length) lanes.push(single('Graphics card', 'gpu', curves.graphics, 100, share));
  if (curves.heat.length) {
    const top = Math.max(100, ...curves.heat.map((point) => Math.ceil(point.average / 10) * 10));
    lanes.push(single('Heat', 'heat', curves.heat, top, (celsius) => heat(celsius, scale)));
  }
  if (curves.battery.length) lanes.push(single('Battery', 'battery', curves.battery, 100, share));
  return lanes;
}
