// Whether Tailscale is on, and the way to turn it on.
import { useSyncExternalStore } from 'react';
import { AppState } from 'react-native';

import phone from '../modules/pocketop-phone/index.ts';
import { needsTailscale } from './lib/offline.ts';
import type { Entry } from './machines.ts';

function follow(listener: () => void): () => void {
  const network = phone.addListener('onNetwork', listener);
  const app = AppState.addEventListener('change', listener);
  return () => {
    network.remove();
    app.remove();
  };
}

export const useTailscale = (): boolean => useSyncExternalStore(follow, () => phone.hasTailscale());

export const openTailscale = (): void => phone.openTailscale();

/** Tailscale is off, and one of these machines waits for it. */
export function useNeedsTailscale(entries: Entry[]): boolean {
  const isOn = useTailscale();
  const waits = useSyncExternalStore(
    (listener) => {
      const stops = entries.map(({ connection }) => connection.subscribe(listener));
      return () => stops.forEach((stop) => stop());
    },
    () => entries.some(({ machine, connection }) => needsTailscale(connection.state.status, machine.hosts)),
  );
  return !isOn && waits;
}
