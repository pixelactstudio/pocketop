// What the screens get from around them: the list of machines everywhere, and one machine on the
// pages of a machine.
import type { Connection, State } from '@pocketop/client/connection.ts';
import type { Permissions } from '@pocketop/protocol';
import { createContext, useContext } from 'react';

import type { Machine } from './session.ts';

export type App = {
  machines: Machine[];
  /** The server knows this device as the owner's. */
  owner: boolean;
  /** The name of the computer of this page, which may be hidden from the list. */
  computer: string;
  /** Asks the server for the list again, such as after a machine was added. */
  reload: () => Promise<void>;
};

export const AppContext = createContext<App>({ machines: [], owner: false, computer: '', reload: async () => {} });
export const useApp = (): App => useContext(AppContext);

export type Screen = {
  machine: Machine;
  connection: Connection;
  state: State;
  online: boolean;
  /** The values on screen are from before. */
  old: boolean;
  /** Nothing new comes, and the frame says why. */
  gone: boolean;
  now: number;
  /** What the machine allows this browser to do. */
  permissions: Permissions;
};

export const ScreenContext = createContext<Screen | null>(null);

/** The machine of a page below `/machines/$id`. */
export function useScreen(): Screen {
  const screen = useContext(ScreenContext);
  if (!screen) throw new Error('Not on a page of a machine.');
  return screen;
}
