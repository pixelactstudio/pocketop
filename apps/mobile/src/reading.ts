// The last values of every machine, read in the background for the widgets and the notifications.
import phone from '../modules/pocketop-phone/index.ts';
import { connectionFor, getMachines, wasSeen, type Entry } from './machines.ts';
import { isMiss, isReading } from './lib/check.ts';
import type { Connection } from './lib/connection.ts';
import { missed, readAll, rests, rowReading, seenReading, type Keeper, type Miss, type Reading } from './lib/reading.ts';
import { Kept } from './lib/storage.ts';
import { eventsFrom, type Message } from './lib/notifications.ts';
import { getNotifications, hear } from './notifications.ts';
import { storage, useKept } from './storage.ts';

/** How long the addresses of one machine get to answer, so that there is time left to ask. */
const CONNECT_MS = 16_000;

const readings = new Map<string, Kept<Reading | null>>();

function kept(id: string): Kept<Reading | null> {
  let found = readings.get(id);
  if (!found) {
    const check = (value: unknown) => (isReading(value) ? value : null);
    readings.set(id, (found = new Kept(storage, `reading.${id}`, check)));
  }
  return found;
}

/** Null when the machine was never read. */
export function getReading(id: string): Reading | null {
  return kept(id).get();
}

export function useReading(id: string): Reading | null {
  return useKept(kept(id));
}

/** After a machine was removed. */
export function forgetReading(id: string): void {
  readings.delete(id);
  storage.remove(`reading.${id}`);
}

const isPaired = (id: string) => getMachines().some(({ machine }) => machine.fingerprint === id);

/** A day of CPU changes slowly. */
const ASK_AGAIN_MS = 15 * 60_000;
const asked = new WeakMap<Connection, number>();

/** For a row of the list of machines, while the machine is connected. Once, then every 15 minutes. */
export function askForRow(id: string, connection: Connection): void {
  const now = Date.now();
  if (now - (asked.get(connection) ?? 0) < ASK_AGAIN_MS) return;
  asked.set(connection, now);
  const range = { from: now - 86_400_000, to: now };
  Promise.all([connection.status(), connection.history({ range, points: 97, metrics: ['cpu.used_percent'] })]).then(
    ([status, series]) => {
      // Not for a machine that was removed meanwhile.
      if (!isPaired(id)) return;
      kept(id).set(rowReading(kept(id).get(), status, series, now));
    },
    () => asked.delete(connection),
  );
}

/**
 * For the widgets, while the app is open: a whole reading over the connection that is there, when the
 * last one is old. The bell of the app says what is new, so nothing is told.
 */
export function askForWidgets(id: string, connection: Connection): void {
  const now = Date.now();
  const age = now - (getReading(id)?.time ?? 0);
  if (connection.state.status !== 'online' || (age >= 0 && age < ASK_AGAIN_MS)) return;
  if (now - (askedAll.get(connection) ?? 0) < 60_000) return;
  askedAll.set(connection, now);
  const wantsPrograms = phone.memoryWidgets().includes(id);
  readAll([{ machine: id, connection, isOwn: false, wantsValues: true, wantsDay: true, wantsPrograms }], keeper(() => {})).catch(console.warn);
}

const askedAll = new WeakMap<Connection, number>();

/** Keeps the values that the open app has just shown. False when there are none that are newer. */
export function keepSeen(id: string, connection: Connection): boolean {
  const seen = seenReading(connection.state, getReading(id), Date.now());
  if (seen) kept(id).set(seen);
  return seen !== null;
}

const keeper = (tell: Keeper['tell']): Keeper => ({
  knows: isPaired,
  eventsFrom: (id, now) => eventsFrom(getNotifications(), id, now),
  hear,
  tell,
  last: getReading,
  keep: (id, reading) => kept(id).set(reading),
});

/** The machines that did not answer the last times. */
const misses = new Kept(storage, 'misses', (value) => (isMisses(value) ? value : {}));

function isMisses(value: unknown): value is Record<string, Miss> {
  return typeof value === 'object' && value !== null && !Array.isArray(value) && Object.values(value).every(isMiss);
}

export type About = {
  /** In which networks the phone is. */
  networks: string;
  /** Somebody has asked for it. Then no machine rests. */
  asked: boolean;
  /** Also what the widgets show, and not only the alerts. */
  values: boolean;
};

let running: Promise<string[]> | null = null;

/**
 * Reads all machines, keeps what they say, and is done after about 25 seconds. What `show` gets
 * counts as told already. Gives back the machines that were not reached, or gave no new values when
 * those were wanted. Also those that rest.
 */
export function readMachines(show: (messages: Message[]) => void, about: About): Promise<string[]> {
  running ??= read(show, about).finally(() => (running = null));
  return running;
}

async function read(show: (messages: Message[]) => void, about: About): Promise<string[]> {
  const start = Date.now();
  const before = misses.get();
  const withMemory = phone.memoryWidgets();
  const wantsDay = about.values && phone.hasWidgets();
  const [awake, resting] = [[] as Entry[], [] as string[]];
  for (const entry of getMachines()) {
    const { fingerprint: id, lastSeen } = entry.machine;
    if (!about.asked && rests(before[id], lastSeen, about.networks, start)) resting.push(id);
    else awake.push(entry);
  }
  const readers = awake.map(({ machine, connection }) => {
    // The open app has a connection already.
    const isOwn = connection.state.status !== 'online';
    return {
      machine: machine.fingerprint,
      connection: isOwn ? connectionFor(machine, CONNECT_MS) : connection,
      isOwn,
      wantsValues: about.values,
      wantsDay,
      wantsPrograms: withMemory.includes(machine.fingerprint),
    };
  });
  const result = await readAll(readers, keeper(show));
  const after: Record<string, Miss> = {};
  for (const id of resting) after[id] = before[id]!;
  const away = [...resting];
  result.machines.forEach(({ machine, isReached, reading }, index) => {
    if (isReached) wasSeen(machine, readers[index]!.connection.state.host);
    if (about.values ? reading !== null && reading.time >= start : isReached) return;
    away.push(machine);
    if (!isReached) after[machine] = missed(before[machine], about.networks, Date.now());
  });
  if (Object.keys({ ...before, ...after }).length > 0) misses.set(after);
  return away.filter(isPaired);
}
