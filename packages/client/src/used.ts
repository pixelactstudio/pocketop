// What the pages of one process, service or container say about values: what was used over time,
// the scale of cores, the tree of a family, and the ports.
import type { Port, Process, UsagePoint } from '@pocketop/protocol';

import { placeOf, PLACES } from './addresses.ts';
import { cleanText } from './check.ts';
import { branchesOf, MEASURES, type Branch, type Measure } from './programs.ts';
import { inHeldOrder } from './running.ts';

/**
 * What one step of the records says: percent of one core, bytes of memory, or bytes per second on
 * the disks or the network. Null when nothing was recorded in it.
 */
export function usedAt(point: UsagePoint, measure: Measure): number | null {
  if (point.lasting <= 0) return null;
  if (measure === 'memory') return point.memory;
  if (measure === 'cpu') return (point.cpuMs / point.lasting) * 100;
  const bytes = measure === 'disk' ? point.readBytes + point.writtenBytes : point.downBytes + point.upBytes;
  return (bytes / point.lasting) * 1000;
}

/** The average over all that was recorded, and the highest step. Null when nothing was. */
export function usedOver(points: UsagePoint[], measure: Measure): { average: number; peak: number } | null {
  let [sum, lasting, peak] = [0, 0, 0];
  for (const point of points) {
    const value = usedAt(point, measure);
    if (value === null) continue;
    sum += value * point.lasting;
    lasting += point.lasting;
    peak = Math.max(peak, value);
  }
  return lasting > 0 ? { average: sum / lasting, peak } : null;
}

/** The cores at the upper line of a graph of percent of one core: 0.1, 1, or a power of two. */
export function coresTop(percent: number): number {
  const cores = percent / 100;
  if (cores <= 0.1) return 0.1;
  return cores <= 1 ? 1 : 2 ** Math.ceil(Math.log2(cores));
}

/** `0.1 cores`, `1 core`: how the upper line of a graph of cores is named. */
export const topName = (cores: number): string => `${cores} ${cores === 1 ? 'core' : 'cores'}`;

/** A process in a tree, and which lines stand before it. */
export type TreeEntry = {
  process: Process;
  /** 1 for one that none of the others started. */
  level: number;
  /** Another one follows on its level. */
  more: boolean;
  /** Bit `n - 1` is set when the line of level `n`, above its own, goes on past this row. */
  through: number;
};

/** The bits of `through`. Far more than any screen draws. */
const DEEPEST = 30;

/**
 * The rows of a tree. `by` orders those of one parent: the one that uses the most first, the oldest
 * first so that rows stand still, or as they come in a list, which then has all of them.
 */
export function treeRows(branches: Branch[], by: Measure | 'started' | Process[]): TreeEntry[] {
  const place = new Map(Array.isArray(by) ? by.map((process, index) => [process.pid, index]) : []);
  const order = (a: Process, b: Process): number => {
    if (Array.isArray(by)) return place.get(a.pid)! - place.get(b.pid)!;
    return (by === 'started' ? a.started - b.started : MEASURES[by](b) - MEASURES[by](a)) || a.pid - b.pid;
  };
  const below = (list: Branch[], level: number, through: number) =>
    [...list]
      .sort((a, b) => order(a.process, b.process))
      .map((branch, index) => ({ branch, level, more: index < list.length - 1, through }))
      .reverse();
  const rows: TreeEntry[] = [];
  // Without recursion, because a chain of processes can be very long.
  const stack = below(branches, 1, 0);
  for (let next = stack.pop(); next; next = stack.pop()) {
    const { branch, level, more, through } = next;
    rows.push({ process: branch.process, level, more, through });
    const under = more && level <= DEEPEST ? through | (1 << (level - 1)) : through;
    for (const child of below(branch.children, level + 1, under)) stack.push(child);
  }
  return rows;
}

/**
 * The tree while a finger is on it: those of one parent keep their order, one that is gone stays,
 * and one that is new comes last below the one that started it.
 */
export function inHeldTree(now: TreeEntry[], held: TreeEntry[]): TreeEntry[] {
  const list = inHeldOrder(
    now.map((entry) => entry.process),
    held.map((entry) => entry.process),
    (process) => process.pid,
  );
  return treeRows(branchesOf(list), list);
}

/** A line in the column of a level: `own` turns to the row, `on` goes on below it. */
export type TreeLine = { column: number; own: boolean; on: boolean };

/**
 * What is drawn before a row when there is room for `most` columns. A row deeper than that has no
 * line of its own: in the last column it would say that another one started it.
 */
export function treeLines({ level, more, through }: Omit<TreeEntry, 'process'>, most: number): TreeLine[] {
  const lines: TreeLine[] = [];
  for (let column = 1; column < level && column <= most; column++) {
    if (through & (1 << (column - 1))) lines.push({ column, own: false, on: true });
  }
  if (level <= most) lines.push({ column: level, own: true, on: more });
  return lines;
}

/** `None`, `8096, Tailscale`, `5432, only atlas` or `80, 443`. */
export function portsText(ports: Pick<Port, 'port' | 'address'>[], machine: string): string {
  if (ports.length === 0) return 'None';
  const numbers = [...new Set(ports.map(({ port }) => port))].sort((a, b) => a - b);
  const places = new Set(ports.map(({ address }) => placeOf(address)));
  const [place] = places;
  const who = places.size > 1 || place === 'all' || !place ? null : place === 'machine' ? `only ${machine}` : PLACES[place];
  return [numbers.slice(0, 4).join(', ') + (numbers.length > 4 ? ` and ${numbers.length - 4} more` : ''), who]
    .filter(Boolean)
    .join(', ');
}

/** The path of a file apart from its name, for both kinds of slashes. */
export function splitPath(path: string): { name: string; folder: string } {
  const at = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return at < 0 ? { name: path, folder: '' } : { name: path.slice(at + 1) || path, folder: path.slice(0, at) || '/' };
}

/** What happened to a service or container, without its name: `Restarted` of `nginx.service was restarted`. */
export function eventWord(message: string, name: string): { title: string; severity: 'info' | 'warning' | 'critical' } {
  const rest = message.startsWith(`${name} `) ? message.slice(name.length + 1) : message;
  const said = rest === 'was restarted' ? 'restarted' : cleanText(rest, 200);
  const severity = said === 'failed' ? 'critical' : said === 'ended and was restarted' ? 'warning' : 'info';
  return { title: said.charAt(0).toUpperCase() + said.slice(1), severity };
}
