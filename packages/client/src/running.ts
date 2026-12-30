// The lists of the tab Running: which processes make one row, in which order, and what stays in its
// place while a finger is on the list.
import type { Process } from '@pocketop/protocol';

import { cores, coresParts, size, speed } from './format.ts';
import { families, MEASURES, rowsOf, sumOf, type Family, type Measure, type Use } from './programs.ts';

export const SORTS = ['CPU', 'Memory', 'Disk', 'Network', 'Name'] as const;
export type Sort = (typeof SORTS)[number];

export const MEASURE_OF: Record<Sort, Measure> = {
  CPU: 'cpu',
  Memory: 'memory',
  Disk: 'disk',
  Network: 'network',
  Name: 'cpu',
};

/** Processes of the same name, service and container, as one row. In the tree, a whole family. */
export type Row = {
  key: string;
  name: string;
  /** Of a family in the tree. */
  kind?: Family['kind'];
  /** Those of the row, the one that uses the most first. */
  processes: Process[];
  use: Use;
};

/** `nginx` for `nginx.service`. Windows names have no ending. */
export const shortService = (name: string): string => name.replace(/\.service$/, '');

/** What a process runs in: its container, else its service under the short name, else nothing. */
export const whereOf = ({ container, service }: { container: string | null; service: string | null }): string | null =>
  container ?? (service === null ? null : shortService(service));

export const keyOf = ({ name, service, container }: Process): string => JSON.stringify([name, service, container]);

/** The values as far as a row shows them. Rows that look the same then keep their places. */
const STEPS: Record<Measure, (value: number) => number> = {
  cpu: (percent) => Number(coresParts(percent).number),
  memory: (bytes) => Math.round(bytes / 1024 ** 2),
  disk: (rate) => Math.round(rate / 1024),
  network: (rate) => Math.round(rate / 1024),
};

/** Much faster than `localeCompare`, which counts for hundreds of rows each second. */
const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

/** The most first, or by name. Equal ones by name and then by key, so idle rows stand still. */
export function sorted<T extends { name: string; key: string; use: Use }>(items: T[], sort: Sort): T[] {
  const measure = MEASURE_OF[sort];
  // Once for each item, and not for each comparison.
  const rows = items.map((item) => ({
    item,
    name: item.name.toLowerCase(),
    value: sort === 'Name' ? 0 : STEPS[measure](MEASURES[measure](item.use)),
  }));
  rows.sort((a, b) => b.value - a.value || byText(a.name, b.name) || byText(a.item.key, b.item.key));
  return rows.map(({ item }) => item);
}

/** The one that uses the most first. */
function byMeasure(processes: Process[], sort: Sort): Process[] {
  const value = (process: Process) => STEPS[MEASURE_OF[sort]](MEASURES[MEASURE_OF[sort]](process));
  return processes.sort((a, b) => value(b) - value(a) || a.pid - b.pid);
}

export function rowsOfProcesses(processes: Process[], sort: Sort): Row[] {
  const groups = new Map<string, Process[]>();
  for (const process of processes) {
    const key = keyOf(process);
    const group = groups.get(key);
    if (group) group.push(process);
    else groups.set(key, [process]);
  }
  const rows = [...groups].map(([key, members]) => {
    byMeasure(members, sort);
    return { key, name: members[0]!.name, processes: members, use: sumOf(members) };
  });
  return sorted(rows, sort);
}

/** The rows of the tree: each family with all of its processes. */
export function rowsOfFamilies(processes: Process[], sort: Sort): Row[] {
  const rows = families(processes, MEASURE_OF[sort]).map(({ kind, name, use, branches }) => {
    const members = byMeasure(rowsOf(branches).map((row) => row.process), sort);
    // By the full name: `x.service` of the system and `x` of a user are shown alike.
    const { pid, container, service } = branches[0]!.process;
    const key = kind === 'process' ? `process ${pid}` : `${kind} ${container ?? service}`;
    return { key, name, kind, processes: members, use };
  });
  return sorted(rows, sort);
}

/** The value of the sorting, and the one below it. */
export function shownValues(use: Omit<Use, 'processes'>, sort: Sort): { value: string; other: string } {
  const [cpu, memory] = [cores(use.cpu), size(use.memory)];
  if (sort === 'Memory') return { value: memory, other: cpu };
  if (sort === 'Disk') return { value: speed(use.readRate + use.writeRate), other: cpu };
  if (sort === 'Network') {
    const measured = use.downRate !== null || use.upRate !== null;
    return { value: measured ? speed(MEASURES.network(use)) : '–', other: cpu };
  }
  return { value: cpu, other: memory };
}

/**
 * The items in the order they had when the finger came down. One that is gone keeps its place with
 * what it last showed, and one that is new comes at the end, so that nothing moves under the finger.
 */
export function inHeldOrder<T>(now: T[], held: T[], keyOf: (item: T) => string | number): T[] {
  const byKey = new Map(now.map((item) => [keyOf(item), item]));
  const kept = held.map((item) => {
    const found = byKey.get(keyOf(item));
    byKey.delete(keyOf(item));
    return found ?? item;
  });
  return [...kept, ...byKey.values()];
}

/** The same for the rows of a list, and for the processes within each of them. */
export function inHeldRows(now: Row[], held: Row[]): Row[] {
  const before = new Map(held.map((row) => [row.key, row.processes]));
  return inHeldOrder(now, held, (row) => row.key).map((row) => {
    const order = before.get(row.key);
    return order ? { ...row, processes: inHeldOrder(row.processes, order, (process) => process.pid) } : row;
  });
}
