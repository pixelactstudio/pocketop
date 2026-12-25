// What the pages of one process, service or container say about values: what was used over time,
// the scale of cores, the tree of a family, and the ports.
import type { Port, Process, UsagePoint } from '@pocketop/protocol';

import { placeOf, PLACES } from './addresses.ts';
import { cleanText } from './check.ts';
import { MEASURES, type Branch, type Measure } from './programs.ts';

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

/** The rows of a tree, the one that uses the most first among those of one parent. */
export function treeRows(
  branches: Branch[],
  measure: Measure,
): { process: Process; level: number; /** Another one follows on its level. */ more: boolean }[] {
  const byUse = (list: Branch[]) =>
    [...list].sort((a, b) => MEASURES[measure](b.process) - MEASURES[measure](a.process) || a.process.pid - b.process.pid);
  const rows: { process: Process; level: number; more: boolean }[] = [];
  // Without recursion, because a chain of processes can be very long.
  const push = (list: Branch[], level: number) =>
    byUse(list)
      .map((branch, place) => ({ branch, level, more: place < list.length - 1 }))
      .reverse();
  const stack = push(branches, 1);
  for (let next = stack.pop(); next; next = stack.pop()) {
    rows.push({ process: next.branch.process, level: next.level, more: next.more });
    for (const child of push(next.branch.children, next.level + 1)) stack.push(child);
  }
  return rows;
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
