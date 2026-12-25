// The current state of a machine, put together from its updates.
import type { Needs, Process, Snapshot, Update } from '@pocketop/protocol';

import {
  isBattery,
  isBusiest,
  isContainer,
  isCpu,
  isDisk,
  isFan,
  isGpu,
  isMemory,
  isNetwork,
  isPort,
  isProcess,
  isService,
  isTemperature,
  list,
} from './check.ts';

export type Live = Snapshot;

export const NOTHING: Live = {
  time: 0,
  uptimeSecs: 0,
  cpu: null,
  memory: null,
  disks: [],
  networks: [],
  temperatures: [],
  batteries: [],
  gpus: [],
  processes: [],
  services: [],
  containers: [],
  ports: [],
  fans: [],
  busiest: null,
};

export const NO_NEEDS: Needs = {
  cpu: false,
  memory: false,
  disks: false,
  networks: false,
  temperatures: false,
  batteries: false,
  gpus: false,
  processes: false,
  services: false,
  containers: false,
  ports: false,
  fans: false,
  busiest: false,
};

/** The same as `Update::apply` in the agent. Sections that did not change keep their identity. */
export function apply(live: Live, update: Update): Live {
  return {
    time: Number(update.time) || live.time,
    uptimeSecs: Number(update.uptimeSecs) || live.uptimeSecs,
    cpu: isCpu(update.cpu) ? update.cpu : live.cpu,
    memory: isMemory(update.memory) ? update.memory : live.memory,
    disks: list(update.disks, isDisk, 200) ?? live.disks,
    networks: list(update.networks, isNetwork, 200) ?? live.networks,
    temperatures: list(update.temperatures, isTemperature, 200) ?? live.temperatures,
    batteries: list(update.batteries, isBattery, 20) ?? live.batteries,
    gpus: list(update.gpus, isGpu, 20) ?? live.gpus,
    processes: applyProcesses(live.processes, update.processes),
    services: list(update.services, isService, 5000) ?? live.services,
    containers: list(update.containers, isContainer, 5000) ?? live.containers,
    ports: list(update.ports, isPort, 70_000) ?? live.ports,
    fans: list(update.fans, isFan, 200) ?? live.fans,
    busiest: isBusiest(update.busiest) ? update.busiest : live.busiest,
  };
}

function applyProcesses(processes: Process[], changes: Update['processes']): Process[] {
  const changed = list(changes?.changed, isProcess, 20_000) ?? [];
  const gone = new Set(Array.isArray(changes?.gone) ? changes.gone : []);
  if (changed.length === 0 && gone.size === 0) return processes;
  const next = new Map<number, Process>();
  for (const process of processes) if (!gone.has(process.pid)) next.set(process.pid, process);
  for (const process of changed) next.set(process.pid, process);
  return [...next.values()];
}

/** One moment in the small graphs of the overview. Null when it was not watched then. */
export type Sample = { time: number } & Record<
  'cpu' | 'memory' | 'down' | 'up' | 'read' | 'write' | 'gpu',
  number | null
>;

export const TREND_MS = 120_000;

/**
 * What was known at one moment of the last minute, and what of it was watched then. Moments share
 * what did not change, so they cost little.
 */
export type Moment = {
  live: Live;
  /** With `busiest`, an older agent sends all processes instead: see `busiestPrograms`. */
  watched: Needs;
  /** What was counted since the reading before covers too little time to be told. */
  short?: boolean;
};

/** What is counted since the reading before, and not read off as it is. */
const COUNTED = { cpu: false, networks: false, disks: false, busiest: false, processes: false };

/** What a graph can take from a moment. */
export const told = ({ watched, short }: Moment): Needs => (short ? { ...watched, ...COUNTED } : watched);

/** A little more than the minute that the graphs show, so that a line reaches their left edge. */
export const RECENT_MS = 65_000;

/** After this long without a reading, the graphs start empty again. */
const PAUSE_MS = 5_000;
/** What was counted over less time than this is noise. */
const SHORTEST_MS = 500;

/** Adds the latest moment, and drops those that no graph shows any more. */
export function remember(recent: Moment[], live: Live, watched: Needs): Moment[] {
  const oldest = live.time - RECENT_MS;
  const kept = recent.filter(({ live: { time } }) => time > oldest && time < live.time);
  const since = live.time - (kept.at(-1)?.live.time ?? -Infinity);
  // The first reading after a pause covers an unknown time, often almost none.
  if (since > PAUSE_MS) return [{ live, watched, short: true }];
  return [...kept, { live, watched, short: since < SHORTEST_MS }];
}

export type Dot = { time: number; value: number };

/**
 * The live graph of anything: memory of one program, writes of one disk, one sensor. Moments in
 * which `need` was not watched, or `value` finds nothing, are left out.
 */
export function curve(
  recent: Moment[],
  need: keyof Needs,
  value: (live: Live) => number | null | undefined,
): Dot[] {
  const dots: Dot[] = [];
  for (const moment of recent) {
    const { live } = moment;
    const found = told(moment)[need] ? value(live) : null;
    if (typeof found === 'number') dots.push({ time: live.time, value: found });
  }
  return dots;
}

/** What is measured of the power: the processor and the graphics cards. Null when nothing is. */
export function watts(live: Live): number | null {
  const parts = [live.cpu?.watts, ...live.gpus.map((gpu) => gpu.watts)];
  const measured = parts.filter((part) => typeof part === 'number');
  return measured.length > 0 ? sum(measured, (part) => part) : null;
}

export function sample(live: Live, watched: Needs): Sample {
  const physical = watched.networks ? live.networks.filter((network) => network.physical) : null;
  const disks = watched.disks ? live.disks : null;
  const { cpu, memory } = live;
  return {
    time: live.time,
    cpu: watched.cpu && cpu ? cpu.usage : null,
    memory: watched.memory && memory ? percent(memory.used, memory.total) : null,
    down: physical && sum(physical, (network) => network.downRate),
    up: physical && sum(physical, (network) => network.upRate),
    read: disks && sum(disks, (disk) => disk.readRate),
    write: disks && sum(disks, (disk) => disk.writeRate),
    gpu: watched.gpus ? Math.max(0, ...live.gpus.map((gpu) => gpu.usage ?? 0)) : null,
  };
}

export function sum<T>(items: T[], value: (item: T) => number): number {
  return items.reduce((total, item) => total + value(item), 0);
}

export function percent(part: number, whole: number): number {
  return whole > 0 ? Math.min(100, (part / whole) * 100) : 0;
}

/** What the hottest sensor says, in °C. */
export function hottest({ temperatures }: Live): number | null {
  return temperatures.length > 0 ? Math.max(...temperatures.map(({ celsius }) => celsius)) : null;
}

/** The disk that will be full first. */
export function fullest(live: Live): { mount: string; percent: number } | null {
  let result = null;
  for (const disk of live.disks) {
    const used = percent(disk.used, disk.total);
    if (!result || used > result.percent) result = { mount: disk.mount, percent: used };
  }
  return result;
}
