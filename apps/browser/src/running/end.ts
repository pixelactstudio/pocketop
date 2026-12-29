// Ending and restarting: what goes with it, in which order, and what to do when the machine does
// not do it.
import { shellWord } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import { plural } from '@pocketop/client/format.ts';
import { shortService } from '@pocketop/client/running.ts';
import type { Process, Service } from '@pocketop/protocol';

/** A PID is used again by another process. With when it started, it is one. */
export type Which = Pick<Process, 'pid' | 'started' | 'name'>;

export const same = (a: Which, b: Which): boolean => a.pid === b.pid && a.started === b.started;
export const keyOfProcess = ({ pid, started }: Which): string => `${pid} ${started}`;

/** All that these processes started, down to the last, without themselves. */
export function startedBy(roots: readonly Process[], all: readonly Process[]): Process[] {
  const children = new Map<number, Process[]>();
  for (const one of all) {
    if (one.parent === null) continue;
    const known = children.get(one.parent);
    if (known) known.push(one);
    else children.set(one.parent, [one]);
  }
  const seen = new Set(roots.map(keyOfProcess));
  const found: Process[] = [];
  const open = [...roots];
  for (let next = open.pop(); next; next = open.pop()) {
    for (const child of children.get(next.pid) ?? []) {
      // One that is older than its parent has the PID of another one in mind.
      if (child.started < next.started || seen.has(keyOfProcess(child))) continue;
      seen.add(keyOfProcess(child));
      found.push(child);
      open.push(child);
    }
  }
  return found;
}

/** What else stops when these end, one sentence each. Nothing that is not known. */
export function endsWith(targets: readonly Process[], all: readonly Process[], services: readonly Service[]): string[] {
  const one = targets.length === 1;
  const said: string[] = [];
  const more = startedBy(targets, all).length;
  if (more > 0) {
    said.push(
      `${one ? 'It' : 'They'} started ${plural(more, 'other process', 'other processes')}, which may end with ${one ? 'it' : 'them'}.`,
    );
  }
  const pids = new Set(targets.map(({ pid }) => pid));
  for (const service of services) {
    if (service.pid === null || !pids.has(service.pid)) continue;
    said.push(`${one ? 'It is' : 'One of them is'} the main process of the service ${clean(shortService(service.name))}, which stops with it.`);
  }
  const keys = new Set(targets.map(keyOfProcess));
  for (const container of new Set(targets.map((target) => target.container))) {
    if (container === null) continue;
    if (all.every((other) => other.container !== container || keys.has(keyOfProcess(other)))) {
      said.push(`The container ${clean(container)} has no other process, so it stops.`);
    }
  }
  return said;
}

/** As the agent says it. A process that is gone is what was asked for. */
const ENDED = 'This process has already ended.';

export type Ended = { failed: { one: Which; why: string }[]; left: Which[]; unseen: Which[] };

/**
 * Asks each to close, those that started first before the ones they started, and waits until they
 * are gone. `left` are those that were asked and still run after `patience`. `runs` is null while
 * there is no list to look in, such as after the connection was lost: then nothing counts as ended,
 * and those are `unseen`.
 */
export async function endThem(
  targets: readonly Which[],
  kill: (one: Which) => Promise<void>,
  runs: (one: Which) => boolean | null,
  pause: (ms: number) => Promise<void> = (ms) => new Promise((done) => setTimeout(done, ms)),
  patience = 6000,
): Promise<Ended> {
  const failed: Ended['failed'] = [];
  const asked: Which[] = [];
  for (const one of [...targets].sort((a, b) => a.started - b.started || a.pid - b.pid)) {
    // Gone already, such as with the one that started it.
    if (runs(one) === false) continue;
    try {
      await kill(one);
      asked.push(one);
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      if (why !== ENDED) failed.push({ one, why });
    }
  }
  const notGone = (one: Which) => runs(one) !== false;
  let left = asked.filter(notGone);
  for (let waited = 0; left.length > 0 && waited < patience; waited += 250) {
    await pause(250);
    left = left.filter(notGone);
  }
  return { failed, left: left.filter((one) => runs(one) === true), unseen: left.filter((one) => runs(one) === null) };
}

const NOT_ALLOWED = /permission|not permitted|access is denied|authentication|does not permit/i;

/** The words that the client has for a refusal speak of the phone that it was written for. */
export const inBrowser = (why: string): string => why.replace('this phone', 'this browser');

/** Why not everything ended, in the machine's words and with what to do. Null when all did. */
export function notEnded({ failed, left, unseen }: Ended, count: number, machine: string): string | null {
  const first = failed[0];
  if (first) {
    const many = count > 1 ? `${failed.length} of ${count} were not ended. ${clean(first.one.name)} (${first.one.pid}): ` : '';
    const todo = NOT_ALLOWED.test(first.why)
      ? ` It may belong to another user or to the system. To end it, run "sudo pocketop" on ${machine} and press x on it.`
      : '';
    return `${many}${inBrowser(first.why)}${todo}`;
  }
  const still = left[0];
  if (!still) {
    const lost = unseen[0];
    if (!lost) return null;
    const who = unseen.length === 1 ? `${clean(lost.name)} (${lost.pid}) was` : `${unseen.length} processes were`;
    return `${who} asked to close. Whether that happened cannot be seen: ${machine} has sent no list of processes since.`;
  }
  const what = left.length === 1 ? `${clean(still.name)} (${still.pid}) still runs. It was` : `${left.length} processes still run. They were`;
  // The page cannot force an end: the server passes no such request on.
  return `${what} asked to close and did not yet. To force the end, run "pocketop" on ${machine}, choose it, press x and then f.`;
}

/** The machine's words for why a service did not restart, and what to do about it. */
export function notRestarted(why: string, name: string, system: string, byMachine: boolean, machine: string): string {
  if (byMachine && NOT_ALLOWED.test(why)) {
    const windows = system.startsWith('Windows');
    const command = windows ? `Restart-Service ${shellWord(name)}` : `sudo systemctl restart ${shellWord(name)}`;
    const where = windows ? 'an administrator PowerShell' : 'a terminal';
    return `${inBrowser(why)} Only an administrator may. In ${where} on ${machine}, run: ${command}`;
  }
  return `${inBrowser(why)} The log of the service says more.`;
}
