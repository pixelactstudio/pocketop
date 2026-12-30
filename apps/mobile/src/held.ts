// While a finger holds a live graph, its page shows the moment in which it was touched.
import { useSyncExternalStore } from 'react';
import type { Connection, State } from '@pocketop/client/connection.ts';

let held: { connection: Connection; state: State } | null = null;
const listeners = new Set<() => void>();

const set = (next: typeof held) => {
  held = next;
  for (const listener of listeners) listener();
};

/** Returns a function that lets go. */
export function hold(connection: Connection): () => void {
  const own = { connection, state: connection.state };
  set(own);
  return () => {
    if (held === own) set(null);
  };
}

/** What a page shows: the state now, or the one that is held. */
export const shownOf = (connection: Connection): State => (held?.connection === connection ? held.state : connection.state);

type Subscribe = (listener: () => void) => () => void;
const follows = new WeakMap<Connection, Subscribe>();

/** Hears of both. The same function for a connection each time, as React subscribes anew for another one. */
export function followShown(connection: Connection): Subscribe {
  let follow = follows.get(connection);
  if (!follow) {
    follow = (listener) => {
      const stop = connection.subscribe(listener);
      listeners.add(listener);
      return () => {
        stop();
        listeners.delete(listener);
      };
    };
    follows.set(connection, follow);
  }
  return follow;
}

const subscribe: Subscribe = (listener) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const useIsHeld = (): boolean => useSyncExternalStore(subscribe, () => held !== null);
