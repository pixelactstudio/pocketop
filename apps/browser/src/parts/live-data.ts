// What the live values of the last minute become: the numbers and graphs of one measurement.
import { capacity, share, size, speed } from '@pocketop/client/format.ts';
import { curve, percent, sum, type Live, type Moment } from '@pocketop/client/live.ts';
import { memoryParts, samplesOf } from '@pocketop/client/measures.ts';
import { programsFrom, slices } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import type { Process, Program } from '@pocketop/protocol';

import type { GraphData, Sample } from '../live-graph.tsx';

export const CHIPS = { cpu: 'CPU', memory: 'Memory', network: 'Network', disks: 'Disks', gpu: 'Graphics card' };
export type Chip = keyof typeof CHIPS;

/** The parts of memory, the largest on top, and everything else last. */
const LAYERS = ['layer1', 'layer2', 'layer3', 'layer4', 'layer5'];
export const layerColors = (names: string[]) => [...names.map((_, i) => `var(--${LAYERS[i]})`), 'var(--layer-rest)'];

// Each moment of the last minute is added up once, however often the graph is drawn.
const added = new WeakMap<Process[], Program[]>();
export function programsOf(processes: Process[]): Program[] {
  let programs = added.get(processes);
  if (!programs) added.set(processes, (programs = programsFrom(processes)));
  return programs;
}

export const physicalOf = (live: Live) => live.networks.filter((one) => one.physical);
export const gpuOf = (live: Live) => live.gpus.find((one) => !one.asleep) ?? live.gpus[0];
export const fullestFirst = (live: Live) => [...live.disks].sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total));
export const largestOf = (live: Live) => slices(programsOf(live.processes), 'memory', 5, live.memory?.used ?? 0);
export const speeds = (live: Live, chip: 'network' | 'disks'): [number, number] =>
  chip === 'network'
    ? [sum(physicalOf(live), (one) => one.downRate), sum(physicalOf(live), (one) => one.upRate)]
    : [sum(live.disks, (disk) => disk.readRate), sum(live.disks, (disk) => disk.writeRate)];

/** The scale of a graph in one line: `2 MB/s` and not `2.0 MB/s`. */
const scaleOf = (rate: number) => speed(rate).replace('.0 ', ' ');

/** What the live graph of one measurement draws. */
export function graphOf(chip: Chip, live: Live, recent: Moment[]): GraphData {
  if (chip === 'memory') {
    const names = largestOf(live).slices.map(({ name }) => name);
    const total = live.memory?.total ?? 1;
    return {
      samples: samplesOf(recent, 'processes', (then) =>
        then.memory ? memoryParts(programsOf(then.processes), names, then.memory.used) : null,
      ) as Sample[],
      top: total,
      layers: layerColors(names),
      words: (parts) => [size(sum(parts, (part) => part))],
      scale: [capacity(total), ''],
    };
  }
  if (chip === 'network' || chip === 'disks') {
    const samples = samplesOf(recent, chip === 'network' ? 'networks' : 'disks', (then) => speeds(then, chip)) as Sample[];
    const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values)), 1024);
    const [first, second] = chip === 'network' ? ['down', 'up'] : ['read', 'written'];
    return {
      samples,
      top,
      words: ([a = 0, b = 0]) => [`${speed(a)} ${first}`, `${speed(b)} ${second}`],
      scale: [scaleOf(top), scaleOf(top / 2)],
    };
  }
  const name = gpuOf(live)?.name;
  const dots = curve(recent, chip === 'cpu' ? 'cpu' : 'gpus', (then) =>
    chip === 'cpu' ? then.cpu?.usage : then.gpus.find((one) => one.name === name)?.usage,
  );
  return {
    samples: dots.map(({ time, value }) => ({ time, values: [value] })),
    top: 100,
    words: ([value = 0]) => [share(value)],
    scale: ['100%', '50%'],
  };
}
