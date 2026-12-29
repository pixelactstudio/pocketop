// The switches "Usage data" and "Crash reports" of a machine: what the pages say about them, and
// what of a choice is sent to it.
import type { Telemetry } from '@pocketop/protocol';
import { Disconnected, type Connection } from '@pocketop/client/connection.ts';

import type { Switches } from './telemetry.ts';

/** What was chosen for a machine that does not know it yet. */
export type Wish = Partial<Switches>;

/** By the fingerprint of the machine. */
export type Wishes = Record<string, Wish>;

const BOTH = ['usage', 'crashes'] as const;

export function checkWishes(value: unknown): Wishes {
  const wishes: Wishes = {};
  for (const [id, saved] of Object.entries(typeof value === 'object' && value !== null ? value : {})) {
    for (const which of BOTH) {
      const on = (saved as Record<string, unknown> | null)?.[which];
      if (typeof on === 'boolean') (wishes[id] ??= {})[which] = on;
    }
  }
  return wishes;
}

/** Without a wish, the entry goes away. */
export function withWish(wishes: Wishes, id: string, wish: Wish | null): Wishes {
  const { [id]: _, ...others } = wishes;
  return wish && Object.keys(wish).length > 0 ? { ...others, [id]: wish } : others;
}

export type Known = {
  online: boolean;
  /** Pocketop there is older than these switches, and sends nothing. */
  old: boolean;
  /** Whether this phone may turn something on there. Null before it was connected. */
  may: boolean | null;
  /** What the machine said last. */
  telemetry: Telemetry | null;
  wish: Wish | undefined;
};

/** The line below the name of a machine. */
export function machineLine({ online, old, telemetry, wish }: Known): string {
  if (old) return 'Sends nothing: this version is older';
  if (wish) return 'Pending';
  if (!telemetry) return online ? 'Reading' : 'Cannot be reached';
  const { usage, crashes, chosen, asks } = telemetry;
  // One of the two can be on while the other one is not decided.
  if (!usage && !crashes && !chosen && asks !== false) return asks ? 'Not decided yet: sends nothing' : 'Sends nothing yet';
  if (usage && crashes) return 'Sends usage data and crash reports';
  return usage ? 'Sends usage data' : crashes ? 'Sends crash reports' : 'Sends nothing';
}

/** What is not known counts as on, so that it can still be turned off. */
export const isOn = (which: keyof Switches, { old, telemetry, wish }: Known): boolean =>
  wish?.[which] ?? (!old && (telemetry?.[which] ?? true));

export const anyOn = (known: Known): boolean => BOTH.some((which) => isOn(which, known));

/** Off in the config file, which only somebody on the machine can change. */
export const offInFile = (which: keyof Switches, { telemetry }: Known): boolean =>
  telemetry !== null && !telemetry[which] && telemetry.inFile.includes(which);

/** What the switch for all machines wishes for one of them: off for all, on only where the phone may. */
export function wishForAll(on: boolean, known: Known): Wish {
  if (!on) return { usage: false, crashes: false };
  // Before the first connection nobody knows. Then the machine decides.
  if (known.old || known.may === false) return {};
  return Object.fromEntries(BOTH.filter((which) => !offInFile(which, known)).map((which) => [which, true]));
}

/** What of a wish goes to a machine. Turning off is always allowed, turning on needs the right. */
export function toSend(wish: Wish, may: boolean): Wish | null {
  const send = Object.fromEntries(Object.entries(wish).filter(([, on]) => !on || may));
  return Object.keys(send).length > 0 ? send : null;
}

/**
 * Reads the switches of a machine whenever it connects, and tells it what was chosen meanwhile. `told`
 * gets what the machine says.
 */
export function follow(
  connection: Pick<Connection, 'state' | 'subscribe' | 'act' | 'telemetry'>,
  wishes: {
    get(): Wish | undefined;
    set(wish: Wish | null): void;
    subscribe(listener: () => void): () => void;
  },
  told: (telemetry: Telemetry) => void,
): { again(): void; stop(): void } {
  /** The wish that was seen to on this connection. Null before anything was. */
  let handled: Wish | undefined | null = null;
  let isBusy = false;
  let isStale = false;
  const look = async () => {
    const { status, tooOldFor, permissions } = connection.state;
    if (status !== 'online') {
      handled = null;
      return;
    }
    const wish = wishes.get();
    if (isBusy || wish === handled || tooOldFor.includes('telemetry')) return;
    isBusy = true;
    handled = wish;
    /** Not when something else was chosen meanwhile, which is still to be sent. */
    const settle = (rest: Wish | null) => {
      if (!wish || wishes.get() !== wish) return;
      handled = rest ?? undefined;
      wishes.set(rest);
    };
    try {
      const send = wish && toSend(wish, permissions.settings);
      if (send) await connection.act({ type: 'setTelemetry', ...send });
      told(await connection.telemetry());
      settle(null);
    } catch (error) {
      if (error instanceof Disconnected) handled = null;
      // Refused: turning on is given up, turning off is tried again with the next connection.
      else if (wish) settle(toSend(wish, false));
    }
    isBusy = false;
    if (isStale) handled = null;
    isStale = false;
    void look();
  };
  const stops = [connection.subscribe(() => void look()), wishes.subscribe(() => void look())];
  void look();
  return {
    again() {
      if (isBusy) isStale = true;
      else handled = null;
      void look();
    },
    stop: () => stops.forEach((stop) => stop()),
  };
}
