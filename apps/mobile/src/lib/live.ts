// The current state of a machine, put together from its updates.
import type { Needs, Process, Snapshot, Update } from '@pocketop/protocol';

import {
  isBattery,
  isCpu,
  isDisk,
  isGpu,
  isMemory,
  isNetwork,
  isProcess,
  isService,
  isTemperature,
  list,
} from './check.ts';

/** What the app shows. Containers and ports are not among it. */
export type Live = Omit<Snapshot, 'containers' | 'ports'>;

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

/** The disk that will be full first. */
export function fullest(live: Live): { mount: string; percent: number } | null {
  let result = null;
  for (const disk of live.disks) {
    const used = percent(disk.used, disk.total);
    if (!result || used > result.percent) result = { mount: disk.mount, percent: used };
  }
  return result;
}
