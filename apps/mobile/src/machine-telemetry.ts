// The switches of the paired machines: what they say, and what they are still to be told. A choice
// for a machine that cannot be reached waits on this phone.
import type { Telemetry } from '@pocketop/protocol';
import { useSyncExternalStore } from 'react';

import { Disconnected } from './lib/connection.ts';
import { checkWishes, toSend, withWish, type Known, type Wish } from './lib/machine-telemetry.ts';
import { Kept } from './lib/storage.ts';
import { getMachines, subscribeToMachines, useMachines, type Entry } from './machines.ts';
import { storage, useKept } from './storage.ts';

const wishes = new Kept(storage, 'telemetry-wishes', checkWishes);

/** What the machines said, while the app runs. */
let answers: Record<string, Telemetry> = {};
const listeners = new Set<() => void>();
const refreshers = new Set<() => void>();

function subscribeToAnswers(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function wishFor(id: string, wish: Wish): void {
  wishes.set(withWish(wishes.get(), id, { ...wishes.get()[id], ...wish }));
}

/** Somebody else can have changed them, such as the config file of a machine. */
export function readMachinesAgain(): void {
  for (const again of refreshers) again();
}

/** Each machine with what is known about its switches. */
export function useMachineSwitches(): { entry: Entry; known: Known }[] {
  const entries = useMachines();
  const waiting = useKept(wishes);
  const told = useSyncExternalStore(subscribeToAnswers, () => answers);
  // As a text, so that the page is only drawn again when one of these changes.
  const links = useSyncExternalStore(
    (listener) => {
      const stops = entries.map(({ connection }) => connection.subscribe(listener));
      return () => stops.forEach((stop) => stop());
    },
    () =>
      JSON.stringify(
        entries.map(({ connection: { state } }) => [
          state.status === 'online',
          state.tooOldFor.includes('telemetry'),
          state.host === null ? null : state.permissions.settings,
        ]),
      ),
  );
  const parsed = JSON.parse(links) as [boolean, boolean, boolean | null][];
  return entries.map((entry, index) => {
    const [online, old, may] = parsed[index]!;
    const id = entry.machine.fingerprint;
    return { entry, known: { online, old, may, telemetry: told[id] ?? null, wish: waiting[id] } };
  });
}

/**
 * Reads the switches of each machine that connects, and tells it what was chosen meanwhile, next to
 * `connectWhileOpen`. Returns a function that ends this.
 */
export function followMachineTelemetry(): () => void {
  const followed = new Map<Entry['connection'], () => void>();
  const update = () => {
    const machines = getMachines();
    for (const [connection, stop] of followed) {
      if (machines.some((entry) => entry.connection === connection)) continue;
      stop();
      followed.delete(connection);
    }
    for (const entry of machines) {
      if (!followed.has(entry.connection)) followed.set(entry.connection, followOne(entry));
    }
    const known = new Set(machines.map(({ machine }) => machine.fingerprint));
    for (const id of Object.keys(wishes.get())) {
      if (!known.has(id)) wishes.set(withWish(wishes.get(), id, null));
    }
  };
  update();
  const stop = subscribeToMachines(update);
  return () => {
    stop();
    for (const end of followed.values()) end();
  };
}

function followOne({ machine, connection }: Entry): () => void {
  const id = machine.fingerprint;
  /** The wish that was seen to on this connection. Null before anything was. */
  let seen: Wish | undefined | null = null;
  let isBusy = false;
  const look = async () => {
    const { status, tooOldFor, permissions } = connection.state;
    if (status !== 'online') {
      seen = null;
      return;
    }
    const wish = wishes.get()[id];
    if (isBusy || wish === seen || tooOldFor.includes('telemetry')) return;
    isBusy = true;
    let lost = false;
    try {
      const send = wish && toSend(wish, permissions.settings);
      if (send) await connection.act({ type: 'setTelemetry', ...send });
      const telemetry = await connection.telemetry();
      answers = { ...answers, [id]: telemetry };
      for (const listener of listeners) listener();
      // Not when something else was chosen meanwhile.
      if (wish && wishes.get()[id] === wish) wishes.set(withWish(wishes.get(), id, null));
    } catch (error) {
      lost = error instanceof Disconnected;
      // Refused: turning on is given up, turning off is tried again with the next connection.
      if (!lost && wish) wishes.set(withWish(wishes.get(), id, toSend(wish, false)));
    }
    seen = lost ? null : wishes.get()[id];
    isBusy = false;
    void look();
  };
  const again = () => {
    seen = null;
    void look();
  };
  refreshers.add(again);
  const stops = [connection.subscribe(() => void look()), wishes.subscribe(() => void look())];
  void look();
  return () => {
    refreshers.delete(again);
    stops.forEach((stop) => stop());
  };
}
