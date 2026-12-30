// The live values under the names that rules use. Has to agree with `Snapshot::readings` and
// view.rs of the agent.
import type { Needs, Process } from '@pocketop/protocol';

import { isState, type Tests } from './condition.ts';
import type { Live } from './live.ts';

export type Value = {
  /** Which disk, sensor, process and so on. Empty when there is only one. */
  name: string;
  value: number;
};

const one = (value: number | null | undefined): Value[] =>
  typeof value === 'number' ? [{ name: '', value }] : [];

/** Leaves out what has no value right now, such as a graphics card that sleeps. */
const each = <T>(items: T[], name: (item: T, index: number) => string, value: (item: T) => number | null) =>
  items.flatMap((item, index) => {
    const found = value(item);
    return found === null ? [] : [{ name: name(item, index), value: found }];
  });

const ratio = (part: number | null, whole: number | null): number | null =>
  part !== null && whole ? (part / whole) * 100 : null;

/** Everything that a condition can compare. Empty when it is not known. */
export function valuesOf(live: Live, what: string): Value[] {
  const { cpu, memory, disks, temperatures, batteries, fans, processes } = live;
  const networks = live.networks.filter(({ physical }) => physical);
  const gpus = live.gpus.filter(({ asleep }) => !asleep);
  const mount = ({ mount }: { mount: string }) => mount;
  const name = ({ name }: { name: string }) => name;
  const label = ({ label }: { label: string }) => label;
  const position = (_: unknown, index: number) => String(index);
  switch (what) {
    case 'cpu.used_percent':
      return one(cpu?.usage);
    case 'cpu.core_used_percent':
      return each(cpu?.cores ?? [], position, (core) => core);
    case 'cpu.load':
      return one(cpu?.load?.[0]);
    case 'cpu.watts':
      return one(cpu?.watts);
    case 'memory.used_percent':
      return one(memory && ratio(memory.used, memory.total));
    case 'memory.used_bytes':
      return one(memory?.used);
    case 'swap.used_percent':
      return one(memory && ratio(memory.swapUsed, memory.swapTotal));
    case 'disk.used_percent':
      return each(disks, mount, (disk) => ratio(disk.used, disk.total));
    case 'disk.free_bytes':
      return each(disks, mount, (disk) => Math.max(0, disk.total - disk.used));
    case 'disk.read_rate':
      return each(disks, mount, (disk) => disk.readRate);
    case 'disk.write_rate':
      return each(disks, mount, (disk) => disk.writeRate);
    case 'disk.busy_percent':
      return each(disks, mount, (disk) => disk.busy ?? null);
    case 'disk.inodes_used_percent':
      return each(disks, mount, (disk) => disk.inodesUsedPercent ?? null);
    case 'disk.failing':
      return each(disks, mount, ({ health }) => (health ? Number(health.failing) : null));
    case 'disk.wear_percent':
      return each(disks, mount, (disk) => disk.health?.wearPercent ?? null);
    case 'network.down_rate':
      return each(networks, name, (network) => network.downRate);
    case 'network.up_rate':
      return each(networks, name, (network) => network.upRate);
    case 'temperature.celsius':
      return each(temperatures, label, (sensor) => sensor.celsius);
    case 'gpu.used_percent':
      return each(gpus, name, (gpu) => gpu.usage);
    case 'gpu.memory_used_percent':
      return each(gpus, name, (gpu) => ratio(gpu.memoryUsed, gpu.memoryTotal));
    case 'gpu.celsius':
      return each(gpus, name, (gpu) => gpu.celsius);
    case 'gpu.watts':
      return each(gpus, name, (gpu) => gpu.watts);
    case 'fan.rpm':
      return each(fans, label, (fan) => fan.rpm);
    case 'battery.percent':
      return each(batteries, position, (battery) => battery.percent);
    case 'battery.watts':
      return each(batteries, position, (battery) => battery.watts);
    case 'battery.discharging':
      return each(batteries, position, (battery) => (battery.state === 'discharging' ? 1 : 0));
    case 'battery.health_percent':
      return each(batteries, position, (battery) => battery.health);
    case 'battery.cycles':
      return each(batteries, position, (battery) => battery.cycles);
    case 'process.cpu_percent':
      return each(processes, name, (process) => process.cpu);
    case 'process.memory_bytes':
      return each(processes, name, (process) => process.memory);
    case 'process.memory_percent':
      return each(processes, name, (process) => ratio(process.memory, memory?.total ?? null));
    default:
      return [];
  }
}

/** A process is found by its name or by the program it runs. */
export const programOf = ({ command }: Process): string => command.split(' ')[0]!;

const NEEDS: Record<string, keyof Needs> = {
  cpu: 'cpu',
  memory: 'memory',
  swap: 'memory',
  disk: 'disks',
  network: 'networks',
  temperature: 'temperatures',
  gpu: 'gpus',
  fan: 'fans',
  battery: 'batteries',
  process: 'processes',
  service: 'services',
  container: 'containers',
};

/** What to watch to compare these conditions with the live values. */
export function needsOf(conditions: (Tests | null)[]): Partial<Needs> {
  const needs: Partial<Needs> = {};
  for (const condition of conditions) {
    for (const what of [condition?.state, ...(condition?.tests.map((test) => test.what) ?? [])]) {
      const need = what && NEEDS[what.split(isState(what) ? ' ' : '.')[0]!];
      if (need) needs[need] = true;
      if (what === 'process.memory_percent') needs.memory = true;
    }
  }
  return needs;
}
