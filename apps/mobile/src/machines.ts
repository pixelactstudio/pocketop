// The paired machines: saved on this phone, and connected while the app is open.
import { useIsFocused } from 'expo-router';
import * as SecureStore from 'expo-secure-store';
import { useEffect, useSyncExternalStore } from 'react';
import { AppState } from 'react-native';
import type { Needs } from '@pocketop/protocol';
import { lastFirst } from '@pocketop/client/addresses.ts';
import { clean } from '@pocketop/client/check.ts';
import { Connection, pair, type Action, type State } from '@pocketop/client/connection.ts';
import type { PairingLink } from '@pocketop/client/link.ts';

import PocketopLink from '../modules/pocketop-link/index.ts';
import phone from '../modules/pocketop-phone/index.ts';
import { followShown, shownOf } from './held.ts';
import { createTransport } from './lib/transport.ts';

export type Machine = {
  /** Says which machine it is. Also names its key in the Keystore and its entry in the secure store. */
  fingerprint: string;
  name: string;
  tags: string[];
  /** `host:port` */
  hosts: string[];
  /** The one of them that led to the machine the last time. Missing when an older version saved it. */
  lastHost?: string | null;
  /** What the machine calls this phone. */
  device: string;
  lastSeen: number | null;
  /** The name of the graphics card that the overview shows. Without one, the app chooses. */
  gpu?: string | null;
};

export type Entry = { machine: Machine; connection: Connection };

const INDEX = 'machines';
/** Set once the user has put the machines in an order. The index keeps that order. */
const ARRANGED = 'arranged';
const entryName = (id: string) => `machine.${id}`;
const keyName = (id: string) => `pocketop.${id}`;

/** When the app was opened, for what is counted since then. */
export const STARTED = Date.now();

const transport = createTransport(PocketopLink);
const listeners = new Set<() => void>();
let entries: Entry[] = load();
let arranged = read<boolean>(ARRANGED, false);
let open = false;
let done: (what: Action['type'] | 'pair' | 'remove') => void = () => {};

/** For counting what is used. `listener` hears of what was done here and on the machines. */
export function followActions(listener: typeof done): void {
  done = listener;
}

function load(): Entry[] {
  return read<string[]>(INDEX, [])
    .map((id) => read<Machine | null>(entryName(id), null))
    .filter((machine) => machine !== null)
    .map(entry);
}

function read<T>(key: string, otherwise: T): T {
  try {
    return JSON.parse(SecureStore.getItem(key) ?? 'null') ?? otherwise;
  } catch {
    // The system lost the key it was encrypted with. Pairing again replaces it.
    return otherwise;
  }
}

// A declaration, so that `load` above can use it while the module is still being read.
function addressOf(machine: Machine) {
  return { ...machine, hosts: lastFirst(machine.hosts, machine.lastHost), key: keyName(machine.fingerprint) };
}

function entry(machine: Machine): Entry {
  const connection = new Connection(transport, addressOf(machine));
  connection.acted = (type) => done(type);
  let online = false;
  connection.subscribe(() => {
    const now = connection.state.status === 'online';
    // Once on arrival and once on departure. In between, the screen says that it is online.
    if (now !== online) {
      change(machine.fingerprint, { lastSeen: Date.now(), lastHost: connection.state.host, ...saidHosts(connection.state) });
    }
    online = now;
  });
  return { machine, connection };
}

/**
 * All addresses that the machine says it has now, so that it is also found from elsewhere and after
 * it got a new one. An older machine says none.
 */
function saidHosts({ hosts }: State): Partial<Machine> {
  return hosts.length > 0 ? { hosts } : {};
}

function publish(next: Entry[]): void {
  entries = next;
  for (const listener of listeners) listener();
}

function saveIndex(next: Entry[]): void {
  SecureStore.setItem(INDEX, JSON.stringify(next.map(({ machine }) => machine.fingerprint)));
}

function change(id: string, parts: Partial<Machine>): void {
  publish(
    entries.map((entry) => {
      if (entry.machine.fingerprint !== id) return entry;
      const machine = { ...entry.machine, ...parts };
      SecureStore.setItem(entryName(id), JSON.stringify(machine));
      return { ...entry, machine };
    }),
  );
}

/** The order of the user, instead of the one by alerts and name. */
export function arrange(ids: string[]): void {
  const next = [...entries].sort((a, b) => ids.indexOf(a.machine.fingerprint) - ids.indexOf(b.machine.fingerprint));
  saveIndex(next);
  SecureStore.setItem(ARRANGED, 'true');
  arranged = true;
  publish(next);
}

export function sortAutomatically(): void {
  SecureStore.setItem(ARRANGED, 'false');
  arranged = false;
  publish([...entries]);
}

export function rename(id: string, name: string, tags: string[]): void {
  change(id, { name: clean(name), tags: [...new Set(tags.map(clean).filter(Boolean))].slice(0, 10) });
}

/** Null lets the app choose again. */
export function pinGpu(id: string, gpu: string | null): void {
  change(id, { gpu });
}

/**
 * Pairing again with the same machine replaces the old pairing. It uses the same key then, so that
 * the machine recognizes this phone. That is also why the key stays when an attempt fails.
 */
export async function add(link: PairingLink): Promise<void> {
  const id = link.fingerprint;
  const welcome = await pair(transport, link, keyName(id));
  const old = paired(link);
  const machine: Machine = {
    fingerprint: id,
    name: old?.machine.name ?? link.name,
    tags: old?.machine.tags ?? [],
    hosts: link.hosts,
    device: welcome.device,
    lastSeen: Date.now(),
    gpu: old?.machine.gpu,
  };
  SecureStore.setItem(entryName(id), JSON.stringify(machine));
  const added = entry(machine);
  // Pairing again keeps the place.
  const next = old ? entries.map((entry) => (entry === old ? added : entry)) : [...entries, added];
  saveIndex(next);
  publish(next);
  old?.connection.stop();
  if (open) added.connection.start();
  done('pair');
}

export function paired(link: PairingLink): Entry | undefined {
  return entries.find(({ machine }) => machine.fingerprint === link.fingerprint);
}

export async function remove(id: string): Promise<void> {
  const removed = entries.find(({ machine }) => machine.fingerprint === id);
  if (!removed) return;
  const next = entries.filter((entry) => entry !== removed);
  saveIndex(next);
  publish(next);
  removed.connection.stop();
  done('remove');
  await PocketopLink.deleteKey(keyName(id));
  await SecureStore.deleteItemAsync(entryName(id));
}

/** Connects to all machines while the app is on the screen. Returns a function that ends this. */
export function connectWhileOpen(): () => void {
  const follow = (state: string) => {
    if (state === 'background' && open) {
      open = false;
      for (const { connection } of entries) connection.stop();
    } else if (state === 'active' && !open) {
      open = true;
      for (const { connection } of entries) connection.start();
    }
  };
  follow(AppState.currentState ?? 'active');
  const subscription = AppState.addEventListener('change', follow);
  let hadTailscale = phone.hasTailscale();
  const network = phone.addListener('onNetwork', () => {
    const has = phone.hasTailscale();
    // Just turned on, so the next attempt need not wait. Does nothing where a connection is there.
    if (has && !hadTailscale && open) for (const { connection } of entries) connection.start();
    hadTailscale = has;
  });
  return () => {
    subscription.remove();
    network.remove();
    follow('background');
  };
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};
const subscribeToNothing = () => () => {};

export function useMachines(): Entry[] {
  return useSyncExternalStore(subscribe, () => entries);
}

export function useArranged(): boolean {
  return useSyncExternalStore(subscribe, () => arranged);
}

/** The same without a screen. */
export const isArranged = (): boolean => arranged;
export const getMachines = (): Entry[] => entries;
export const subscribeToMachines = subscribe;

/**
 * A second connection to a machine, for reading it once. It shares nothing with the one of the open
 * app, so that neither ends the other. All its addresses get a try within `patience`.
 */
export function connectionFor(machine: Machine, patience: number): Connection {
  return new Connection(transport, addressOf(machine), Math.max(5000, patience / Math.max(1, machine.hosts.length)));
}

/** After a machine answered in the background. */
export function wasSeen(id: string, state: State): void {
  change(id, { lastSeen: Date.now(), ...(state.host && { lastHost: state.host }), ...saidHosts(state) });
}

/** How long a page takes to give way to the next, and more. */
const LINGER_MS = 3000;

/**
 * Watches a little longer than the screen is there. The next one mostly needs the same, and without
 * this its graphs would begin with a gap.
 */
export function watchAWhile(connection: Connection, needs: Partial<Needs>): () => void {
  const stop = connection.watch(needs);
  // Services can be named, and the names of two screens at once would be watched anew afterwards.
  return needs.services ? stop : () => void setTimeout(stop, LINGER_MS);
}

/** The state of a machine. Watches what the screen needs, and rests while the screen is hidden. */
export function useMachineState(connection: Connection, needs?: Partial<Needs>): State {
  const focused = useIsFocused();
  useEffect(
    () => (focused && needs ? watchAWhile(connection, needs) : undefined),
    [focused, connection, needs],
  );
  return useSyncExternalStore(focused ? followShown(connection) : subscribeToNothing, () => shownOf(connection));
}

/** Only changes with the alerts, not with every update. */
export function useAlerts(connection: Connection): State['alerts'] {
  return useSyncExternalStore(connection.subscribe, () => connection.state.alerts);
}
