// All machines added up into one, and what the list says when it is pulled far down.
import { clean } from '@pocketop/client/check.ts';
import type { State, Status } from '@pocketop/client/connection.ts';
import { listed, when } from '@pocketop/client/format.ts';
import { curve, sum, watts, type Live } from '@pocketop/client/live.ts';
import { busiestPrograms } from '@pocketop/client/programs.ts';

export type Part = { name: string; state: State };

const threadsOf = ({ cpu }: Live): number => cpu?.cores.length ?? 0;
/** How many threads have work, such as 10.9. */
const busyOf = (live: Live): number => ((live.cpu?.usage ?? 0) / 100) * threadsOf(live);

/** Those that answer, with the most threads first, so that none changes its place with its load. */
export const present = (parts: readonly Part[]): Part[] =>
  parts
    .filter(({ state }) => state.status === 'online' && state.live.cpu !== null)
    .sort((a, b) => threadsOf(b.state.live) - threadsOf(a.state.live) || a.name.localeCompare(b.name));

export type Whole = {
  threads: number;
  busy: number;
  memory: { used: number; total: number };
  disks: { used: number; total: number; count: number };
  down: number;
  up: number;
  processes: number;
  /** Null when no machine measures it. */
  watts: number | null;
  /** The machines that measure it. */
  measured: string[];
  parts: { name: string; busy: number; threads: number; memory: number }[];
};

/** The one computer that these machines would be. */
export function whole(parts: readonly Part[]): Whole {
  const lives = parts.map(({ state }) => state.live);
  const disks = lives.flatMap((live) => live.disks);
  const networks = lives.flatMap((live) => live.networks.filter(({ physical }) => physical));
  const measured = parts.filter(({ state }) => watts(state.live) !== null);
  return {
    threads: sum(lives, threadsOf),
    busy: sum(lives, busyOf),
    memory: { used: sum(lives, ({ memory }) => memory?.used ?? 0), total: sum(lives, ({ memory }) => memory?.total ?? 0) },
    disks: { used: sum(disks, ({ used }) => used), total: sum(disks, ({ total }) => total), count: disks.length },
    down: sum(networks, ({ downRate }) => downRate),
    up: sum(networks, ({ upRate }) => upRate),
    processes: sum(lives, (live) => busiestPrograms(live).processes),
    watts: measured.length ? sum(measured, ({ state }) => watts(state.live)!) : null,
    measured: measured.map(({ name }) => name),
    parts: parts.map(({ name, state: { live } }) => ({
      name,
      busy: busyOf(live),
      threads: threadsOf(live),
      memory: live.memory?.total ?? 0,
    })),
  };
}

/** A legend has no room for more. The others are its rest. */
export const MOST_PARTS = 5;
const SECOND = 1000;
const SHOWN = 64;
/** The machines answer at different times of a second, so the newest one waits for all of them. */
const LATE_MS = 2 * SECOND;
const HOLDS_MS = 3.5 * SECOND;

/**
 * The busy threads of each machine in each second of the last minute, the rest last, as the layers
 * of a graph. The clocks of the machines differ, so all times are those of this phone.
 */
export function layersOf(parts: readonly Part[], now: number): { time: number; values: number[] }[] {
  const lines = parts.map(({ state: { recent, ahead } }) =>
    curve(recent, 'cpu', busyOf).map(({ time, value }) => ({ time: time - (ahead ?? 0), value })),
  );
  const last = Math.floor((now - LATE_MS) / SECOND) * SECOND;
  return Array.from({ length: SHOWN }, (_, index) => last - (SHOWN - 1 - index) * SECOND).flatMap((time) => {
    const found = lines.map((dots) => dots.findLast((dot) => dot.time <= time && dot.time > time - HOLDS_MS)?.value);
    if (found.every((value) => value === undefined)) return [];
    // One that came later did not add anything before.
    const values = found.map((value) => value ?? 0);
    return [{ time, values: [...values.slice(0, MOST_PARTS), sum(values.slice(MOST_PARTS), (value) => value)] }];
  });
}

/** Does not answer, or said no to this phone. */
export const isAway = ({ state: { status } }: Part): boolean => status === 'offline' || status === 'refused';

/** `drift is offline. With it, the computer would have 64 threads.` Null when nothing is missing. */
export function missingText(parts: readonly Part[], threads: number): string | null {
  const away = parts.filter(isAway);
  if (away.length === 0) return null;
  const one = away.length === 1;
  const says = `${listed(away.map(({ name }) => clean(name)))} ${one ? 'is' : 'are'} offline.`;
  // Known when it was connected since the app was opened.
  const more = away.map(({ state }) => threadsOf(state.live));
  if (more.includes(0)) return says;
  return `${says} With ${one ? 'it' : 'them'}, the computer would have ${threads + sum(more, (count) => count)} threads.`;
}

/** The answer to a pull that asks whether they are still running. */
export function stillRunning(
  machines: readonly { name: string; status: Status; lastSeen: number | null }[],
  now: number,
): { says: string; second?: string } {
  const away = machines.filter(({ status }) => status !== 'online');
  const running = machines.length - away.length;
  if (away.length === 0) return { says: machines.length === 1 ? 'Yes, it is still running.' : 'Yes, they are still running.' };
  const [first, ...others] = away;
  const seen = first!.lastSeen === null ? '' : ` since ${when(first!.lastSeen, now)}`;
  return {
    says: running > 0 ? `${running} of ${machines.length} ${running === 1 ? 'is' : 'are'} still running.` : 'No answer.',
    second: others.length
      ? `${listed(away.map(({ name }) => clean(name)))} ${away.some(({ status }) => status === 'refused') ? 'are not connected' : 'have not said anything'}.`
      : `${clean(first!.name)} ${first!.status === 'refused' ? 'refused this phone' : `has not said anything${seen}`}.`,
  };
}
