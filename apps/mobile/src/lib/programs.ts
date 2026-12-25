// Who uses what: programs, families, containers and services, added up from their processes.
import type { Container, Process, Program, Service } from '@pocketop/protocol';

import type { Live } from './live.ts';

export type Use = Pick<Program, 'cpu' | 'memory' | 'readRate' | 'writeRate' | 'downRate' | 'upRate'> & {
  processes: number;
};

const none = (): Use => ({
  processes: 0,
  cpu: 0,
  memory: 0,
  readRate: 0,
  writeRate: 0,
  downRate: null,
  upRate: null,
});

function add(total: Use, more: Omit<Use, 'processes'>, processes = 1): void {
  total.processes += processes;
  total.cpu += more.cpu;
  total.memory += more.memory;
  total.readRate += more.readRate;
  total.writeRate += more.writeRate;
  // Null means that it is not measured, which is not the same as nothing.
  if (more.downRate !== null) total.downRate = (total.downRate ?? 0) + more.downRate;
  if (more.upRate !== null) total.upRate = (total.upRate ?? 0) + more.upRate;
}

export function sumOf(processes: Process[]): Use {
  const total = none();
  for (const process of processes) add(total, process);
  return total;
}

/** All processes with the same name, user, service and container, as the agent adds them up. */
export function programsFrom(processes: Process[]): Program[] {
  const programs = new Map<string, Program>();
  for (const process of processes) {
    const { name, user, service, container } = process;
    const key = JSON.stringify([name, user, service, container]);
    let program = programs.get(key);
    if (!program) programs.set(key, (program = { name, user, service, container, ...none() }));
    add(program, process);
  }
  return [...programs.values()];
}

/** For a screen that watches `busiest`. An older agent sends all processes instead. */
export function busiestPrograms(live: Live): { processes: number; programs: Program[] } {
  return live.busiest ?? { processes: live.processes.length, programs: programsFrom(live.processes) };
}

export const MEASURES = {
  cpu: (use: Omit<Use, 'processes'>) => use.cpu,
  memory: (use: Omit<Use, 'processes'>) => use.memory,
  disk: (use: Omit<Use, 'processes'>) => use.readRate + use.writeRate,
  network: (use: Omit<Use, 'processes'>) => (use.downRate ?? 0) + (use.upRate ?? 0),
} as const;
export type Measure = keyof typeof MEASURES;

/** The most first. Equal ones by name, so that a list of idle processes does not jump. */
export function byUse<T extends Omit<Use, 'processes'> & { name: string }>(items: T[], measure: Measure): T[] {
  const value = MEASURES[measure];
  return [...items].sort((a, b) => value(b) - value(a) || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
}

export type Slice = Use & { name: string };

/**
 * The programs with the same name together, the most first, and everything else as one number.
 * `total` is what the machine uses: the sum of all processes counts shared memory twice.
 * `nameOf` can name the container instead, as for the network.
 */
export function slices(
  programs: Program[],
  measure: Measure,
  most: number,
  total: number,
  nameOf: (program: Program) => string = ({ name }) => name,
): { slices: Slice[]; others: number } {
  const all = new Map<string, Slice>();
  for (const program of programs) {
    const name = nameOf(program);
    let slice = all.get(name);
    if (!slice) all.set(name, (slice = { name, ...none() }));
    add(slice, program, program.processes);
  }
  const value = MEASURES[measure];
  const first = byUse([...all.values()], measure).filter((slice) => value(slice) > 0).slice(0, most);
  return { slices: first, others: Math.max(0, total - first.reduce((sum, slice) => sum + value(slice), 0)) };
}

/** `jellyfin`, `shop` or `tailscaled`: the container if there is one. */
export const containerOrName = ({ name, container }: Program): string => container ?? name;

/** The name or number of the service, container or user that a search can find as well. */
export function finds(process: Process, search: string): boolean {
  const { name, user, service, container, pid } = process;
  const wanted = search.trim().toLowerCase();
  return [name, user, service, container].some((text) => text?.toLowerCase().includes(wanted)) || String(pid) === wanted;
}

/** A process with everything it started that belongs to the same family. */
export type Branch = { process: Process; children: Branch[] };

export type Family = {
  kind: 'container' | 'service' | 'process';
  /** The name of the container, the service or the first process. */
  name: string;
  /** The process that started the family, when it belongs to neither a container nor a service. */
  starter: Process | null;
  use: Use;
  branches: Branch[];
};

/** The process that really started this one. A PID can belong to another process by now. */
function parentOf(process: Process, all: Map<number, Process>): Process | null {
  const parent = process.parent === null ? undefined : all.get(process.parent);
  return parent && parent !== process && parent.started <= process.started ? parent : null;
}

const byPid = (processes: Process[]) => new Map(processes.map((process) => [process.pid, process]));

/** Puts processes below the ones that started them, as far as these are among them. */
export function branchesOf(processes: Process[]): Branch[] {
  const all = byPid(processes);
  const branches = new Map(processes.map((process) => [process.pid, { process, children: [] as Branch[] }]));
  const roots: Branch[] = [];
  const placed = new Set<Process>();
  const oldestFirst = [...processes].sort((a, b) => a.started - b.started);
  for (const start of oldestFirst) {
    // Up to the first one that has its place already. Processes that started in the same second can
    // name each other as parent. Such a circle is cut open where it closes.
    const way = new Set<Process>();
    for (let next: Process | null = start; next && !placed.has(next) && !way.has(next); ) {
      way.add(next);
      next = parentOf(next, all);
    }
    const last = [...way].at(-1);
    for (const process of way) {
      const parent = parentOf(process, all);
      const isCircle = process === last && parent !== null && way.has(parent);
      if (parent && !isCircle) branches.get(parent.pid)!.children.push(branches.get(process.pid)!);
      else roots.push(branches.get(process.pid)!);
      placed.add(process);
    }
  }
  return roots;
}

/** The rows of a tree, each with how deep it stands. */
export function rowsOf(branches: Branch[], depth = 0): { process: Process; depth: number }[] {
  const rows: { process: Process; depth: number }[] = [];
  // Without recursion, because a chain of processes can be very long.
  const stack = branches.map((branch) => ({ branch, depth })).reverse();
  for (let next = stack.pop(); next; next = stack.pop()) {
    rows.push({ process: next.branch.process, depth: next.depth });
    for (const child of [...next.branch.children].reverse()) stack.push({ branch: child, depth: next.depth + 1 });
  }
  return rows;
}

const groupOf = (process: Process): string | null =>
  process.container !== null
    ? `container\n${process.container}`
    : process.service !== null
      ? `service\n${process.service}`
      : null;

/**
 * What a process belongs to: its container, else its service, else the processes of the same
 * program that started each other, as on Windows.
 */
export function familyOf(process: Process, processes: Process[]): Family {
  const group = groupOf(process);
  if (group !== null) return grouped(process, processes.filter((one) => groupOf(one) === group));
  const all = byPid(processes);
  let first = process;
  const seen = new Set([first]);
  for (let parent = parentOf(first, all); parent && !seen.has(parent); parent = parentOf(first, all)) {
    if (parent.name !== first.name || groupOf(parent) !== null) break;
    first = parent;
    seen.add(first);
  }
  const loose = branchesOf(processes.filter((one) => groupOf(one) === null));
  const branch = findBranch(loose, first) ?? { process: first, children: [] };
  return withStarter(branch, all);
}

function findBranch(branches: Branch[], process: Process): Branch | null {
  const stack = [...branches];
  for (let next = stack.pop(); next; next = stack.pop()) {
    if (next.process.pid === process.pid) return next;
    // One by one: a process can have more children than a call can have arguments.
    for (const child of next.children) stack.push(child);
  }
  return null;
}

function grouped({ container, service }: Process, members: Process[]): Family {
  const kind = container !== null ? 'container' : 'service';
  const name = (container ?? service!).replace(/\.service$/, '');
  return { kind, name, starter: null, use: sumOf(members), branches: branchesOf(members) };
}

function withStarter(branch: Branch, all: Map<number, Process>): Family {
  const { process } = branch;
  const members = rowsOf([branch]).map((row) => row.process);
  return {
    kind: 'process',
    name: process.name,
    starter: parentOf(process, all),
    use: sumOf(members),
    branches: [branch],
  };
}

/** All processes as families, the ones that use the most first. */
export function families(processes: Process[], measure: Measure): Family[] {
  const groups = new Map<string, Process[]>();
  const loose: Process[] = [];
  for (const process of processes) {
    const group = groupOf(process);
    if (group === null) loose.push(process);
    else if (groups.has(group)) groups.get(group)!.push(process);
    else groups.set(group, [process]);
  }
  const all = byPid(processes);
  const found = [
    ...[...groups.values()].map((members) => grouped(members[0]!, members)),
    ...branchesOf(loose).map((branch) => withStarter(branch, all)),
  ];
  return byUse(
    found.map((family) => ({ ...family.use, name: family.name, family })),
    measure,
  ).map(({ family }) => family);
}

export type ContainerUse = Container & { use: Use };

/** The engine says how much CPU and memory a container uses. Disk and network come from its processes. */
export function containersWithUse(containers: Container[], processes: Process[]): ContainerUse[] {
  const all = usesOf(processes, 'container');
  return containers.map((container) => {
    const use = all.get(container.name) ?? all.get(container.id) ?? none();
    return {
      ...container,
      use: { ...use, cpu: container.cpu ?? use.cpu, memory: container.memory ?? use.memory },
    };
  });
}

export type ServiceUse = Service & { use: Use };

/** The system knows the memory of a service, with what its processes share counted once. */
export function servicesWithUse(services: Service[], processes: Process[]): ServiceUse[] {
  const all = usesOf(processes, 'service');
  return services.map((service) => {
    const use = all.get(service.name) ?? none();
    return { ...service, use: { ...use, memory: service.memory ?? use.memory } };
  });
}

function usesOf(processes: Process[], by: 'service' | 'container'): Map<string, Use> {
  const uses = new Map<string, Use>();
  for (const process of processes) {
    const name = process[by];
    // What runs in a container belongs to it, and not to the service of the engine.
    if (name === null || (by === 'service' && process.container !== null)) continue;
    let use = uses.get(name);
    if (!use) uses.set(name, (use = none()));
    add(use, process);
  }
  return uses;
}

export type Threads = { atLimit: number; busy: number; some: number; idle: number };

/** How many threads are in each of the four groups. Their limits are fixed: 90, 50 and 10. */
export function threads(cores: number[]): Threads {
  const groups = { atLimit: 0, busy: 0, some: 0, idle: 0 };
  for (const core of cores) groups[core >= 90 ? 'atLimit' : core >= 50 ? 'busy' : core >= 10 ? 'some' : 'idle']++;
  return groups;
}
