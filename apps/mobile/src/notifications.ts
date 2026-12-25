// What all machines told. Follows them while the app is open, and is kept on this phone.
import { getMachines, subscribeToMachines, type Entry } from './machines.ts';
import {
  ALERT_EVENTS,
  checkNotifications,
  eventsFrom,
  follow,
  forget,
  type Message,
  type Notifications,
  type Report,
} from './lib/notifications.ts';
import { Kept } from './lib/storage.ts';
import { getSettings } from './settings.ts';
import { storage, useKept } from './storage.ts';

const kept = new Kept(storage, 'notifications', checkNotifications);

export const getNotifications = kept.get;
export const subscribeToNotifications = kept.subscribe;

export function useNotifications(): Notifications {
  return useKept(kept);
}

/** For the functions of lib/notifications: `changeNotifications((state) => ignore(state, note, 'day', now))`. */
export function changeNotifications(change: (state: Notifications) => Notifications): void {
  kept.set(change(kept.get()));
}

/** Takes in what a machine says. The answer is what the phone has to tell, once. */
export function hear(report: Report): Message[] {
  const { state, tell } = follow(kept.get(), report, getSettings().tell, Date.now());
  kept.set(state);
  return tell;
}

/**
 * Follows the alerts of all connected machines, next to `connectWhileOpen`. `show` gets what the
 * phone has to tell. Returns a function that ends this.
 */
export function followWhileOpen(show: (messages: Message[]) => void): () => void {
  const followed = new Map<Entry['connection'], () => void>();
  const update = () => {
    const machines = getMachines();
    for (const [connection, stop] of followed) {
      if (machines.some((entry) => entry.connection === connection)) continue;
      stop();
      followed.delete(connection);
    }
    for (const entry of machines) {
      if (!followed.has(entry.connection)) followed.set(entry.connection, followOne(entry, show));
    }
    const known = new Set(machines.map(({ machine }) => machine.fingerprint));
    const { notes, ignored, read } = kept.get();
    for (const id of new Set([...notes, ...ignored].map(({ machine }) => machine).concat(Object.keys(read)))) {
      if (!known.has(id)) changeNotifications((state) => forget(state, id));
    }
  };
  update();
  const stop = subscribeToMachines(update);
  return () => {
    stop();
    for (const end of followed.values()) end();
  };
}

function followOne({ machine, connection }: Entry, show: (messages: Message[]) => void): () => void {
  const id = machine.fingerprint;
  let { alerts } = connection.state;
  let round = 0;
  let isCaughtUp = false;
  let isOnline = false;

  /** First what happened while the app was closed. The alerts alone would not say it. */
  const catchUp = async (own: number) => {
    try {
      const there = await connection.time();
      const range = { from: eventsFrom(kept.get(), id, there), to: there + 86_400_000 };
      const events = await connection.events(range, 1000, ALERT_EVENTS).catch(() => []);
      const firing = await connection.firing();
      const time = await connection.time();
      if (own !== round) return;
      isCaughtUp = true;
      show(hear({ machine: id, time, alerts: firing, events }));
    } catch {
      // The connection was lost. The next one begins again.
    }
  };
  const look = () => {
    const { status, alerts: now } = connection.state;
    if ((status === 'online') !== isOnline) {
      isOnline = status === 'online';
      isCaughtUp = false;
      round++;
      if (isOnline) catchUp(round);
    }
    if (now === alerts) return;
    alerts = now;
    const time = Date.now() + (connection.state.ahead ?? 0);
    if (isOnline && isCaughtUp) show(hear({ machine: id, time, alerts, events: [] }));
  };
  look();
  const stop = connection.subscribe(look);
  return () => {
    round++;
    stop();
  };
}
