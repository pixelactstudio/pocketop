// Pull to refresh. Only where a page asks the machine once: values that arrive by themselves need no
// refresh. While the machine is offline it works everywhere, and tries to connect at once.
import { createContext, useEffect, useState, useSyncExternalStore, type ReactElement } from 'react';
import { RefreshControl, type RefreshControlProps } from 'react-native';
import type { Connection, State } from '@pocketop/client/connection.ts';

import phone from '../../modules/pocketop-phone/index.ts';
import { useTheme } from './theme.ts';

/** For what scrolls on a page. */
export const Pull = createContext<ReactElement<RefreshControlProps> | undefined>(undefined);

/** Goes up with each pull, and every answer on the screen is asked for again. */
let round = 0;
/** The answers that are on their way. */
let running = 0;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((listener) => listener());
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const useRound = (): number => useSyncExternalStore(subscribe, () => round);

/** Counts the answer, so that a pull ends when it is there. */
export function counted<T>(answer: Promise<T>): Promise<T> {
  running++;
  changed();
  return answer.finally(() => {
    running--;
    changed();
  });
}

/** Longer than it takes until the questions are on their way. */
const SETTLES_MS = 500;

/** `once` for a page that asks once. The others can be pulled only while the machine is offline. */
export function usePull(connection: Connection, { status }: State, once: boolean): ReactElement<RefreshControlProps> {
  const theme = useTheme();
  const [pulled, setPulled] = useState(false);
  const asking = useSyncExternalStore(subscribe, () => running > 0);
  const busy = asking || status === 'connecting';
  useEffect(() => {
    if (!pulled || busy) return;
    const timer = setTimeout(() => {
      setPulled(false);
      phone.tick().catch(console.warn);
    }, SETTLES_MS);
    return () => clearTimeout(timer);
  }, [pulled, busy]);
  return (
    <RefreshControl
      // Always there, as adding it later would build the page anew.
      enabled={pulled || status === 'offline' || (once && status === 'online')}
      refreshing={pulled}
      onRefresh={() => {
        setPulled(true);
        // Skips the pause before the next attempt. Does nothing where a connection is there.
        connection.start();
        round++;
        changed();
      }}
      colors={[theme.accent]}
      progressBackgroundColor={theme.sheet}
    />
  );
}
