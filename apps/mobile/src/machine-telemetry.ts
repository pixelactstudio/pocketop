// The switches of the paired machines: what they say, and what they are still to be told. A choice
// for a machine that cannot be reached waits on this phone.
import type { Telemetry } from '@pocketop/protocol';
import { useSyncExternalStore } from 'react';

import { checkWishes, follow, withWish, type Known, type Wish } from './lib/machine-telemetry.ts';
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
  const { again, stop } = follow(
    connection,
    {
      get: () => wishes.get()[id],
      set: (wish) => wishes.set(withWish(wishes.get(), id, wish)),
      subscribe: wishes.subscribe,
    },
    (telemetry) => {
      answers = { ...answers, [id]: telemetry };
      for (const listener of listeners) listener();
    },
  );
  refreshers.add(again);
  return () => {
    refreshers.delete(again);
    stop();
  };
}
