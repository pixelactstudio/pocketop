// The last values of every machine, read in the background for the widgets and the notifications.
import phone from '../modules/pocketop-phone/index.ts';
import { connectionFor, getMachines, wasSeen } from './machines.ts';
import { isReading } from './lib/check.ts';
import type { Connection } from './lib/connection.ts';
import { readAll, rowReading, seenReading, type Keeper, type Reading, type Result } from './lib/reading.ts';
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
  readAll([{ machine: id, connection, isOwn: false, wantsPrograms }], keeper(() => {})).catch(console.warn);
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

let running: Promise<Result> | null = null;

/**
 * For the task that Android starts every 15 minutes. Reads all machines, keeps what they say, and is
 * done after about 25 seconds. What `show` gets counts as told already.
 */
export function readMachines(show: (messages: Message[]) => void): Promise<Result> {
  running ??= read(show).finally(() => (running = null));
  return running;
}

async function read(show: (messages: Message[]) => void): Promise<Result> {
  const withMemory = phone.memoryWidgets();
  const readers = getMachines().map(({ machine, connection }) => {
    // The open app has a connection already.
    const isOwn = connection.state.status !== 'online';
    return {
      machine: machine.fingerprint,
      connection: isOwn ? connectionFor(machine, CONNECT_MS) : connection,
      isOwn,
      wantsPrograms: withMemory.includes(machine.fingerprint),
    };
  });
  const result = await readAll(readers, keeper(show));
  result.machines.forEach(({ machine, isReached }, index) => {
    if (isReached) wasSeen(machine, readers[index]!.connection.state.host);
  });
  return result;
}
