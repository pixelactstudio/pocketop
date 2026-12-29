// What Android gets to know while the app is open and while it is not: the messages, the widgets,
// and how often there is something to read.
import { AppState } from 'react-native';

import phone from '../modules/pocketop-phone/index.ts';
import { androidMessage, ignoreTapped, messagesToKeep } from './lib/messages.ts';
import type { Message } from './lib/notifications.ts';
import { Kept } from './lib/storage.ts';
import { widgetData } from './lib/widgets.ts';
import { feed, watchedFor } from './lib/reading.ts';
import { wantsOf } from './lib/widget-setup.ts';
import { getMachines, isArranged, subscribeToMachines, type Entry } from './machines.ts';
import { changeNotifications, getNotifications, subscribeToNotifications } from './notifications.ts';
import { askForWidgets, getReading, keepSeen, readMachines, type About } from './reading.ts';
import { getSettings, subscribeToSettings } from './settings.ts';
import { storage } from './storage.ts';

/** The machines that the last reading did not reach. */
const away = new Kept(storage, 'away', (value): string[] =>
  Array.isArray(value) ? value.filter((id) => typeof id === 'string') : [],
);

/** With the app open, much changes within a moment. */
const TOGETHER_MS = 500;
let timer: ReturnType<typeof setTimeout> | undefined;
let written = '';
let reads = '';

/** Says everything again. Android then ends, starts, takes away and draws what is different. */
async function tellAndroid(): Promise<void> {
  clearTimeout(timer);
  timer = undefined;
  const [now, machines, state, settings] = [Date.now(), getMachines(), getNotifications(), getSettings()];
  const wanted = [settings.tell.on, machines.length > 0, settings.every] as const;
  if (reads !== wanted.join()) phone.setReading(...wanted);
  reads = wanted.join();
  phone.keepMessages(messagesToKeep(state, now));
  const sources = machines.map(({ machine: { fingerprint: id, name, lastSeen } }) => ({
    id,
    name,
    lastSeen,
    reading: getReading(id),
    away: away.get().includes(id),
  }));
  const text = JSON.stringify(widgetData(settings, sources, state, now, isArranged()));
  if (text === written) return;
  await phone.setWidgets(text);
  written = text;
}

const soon = () => {
  timer ??= setTimeout(() => tellAndroid().catch(console.warn), TOGETHER_MS);
};

/** "Ignore for a day" on a message, which Android has kept for the app. */
async function takeIgnored(): Promise<void> {
  const taps = phone.ignored();
  if (taps.length === 0) return;
  changeNotifications((state) => ignoreTapped(state, taps));
  await tellAndroid();
  phone.forgetIgnored(taps.map(({ id }) => id));
}

/** Reads all machines now. `show` gets what there is to tell of each one as soon as it has answered. */
export async function readForWidgets(
  about: About = { networks: '', asked: true, values: true },
  show: (messages: Message[]) => void = () => {},
): Promise<void> {
  away.set(await readMachines(show, about));
  await tellAndroid();
}

/** What the open app has seen this short ago needs no reading. */
const FRESH_MS = 60_000;

/**
 * The widgets get the values that the app has just shown when it leaves the screen. So while there is
 * a widget, all that they show is read from time to time on every page. Returns a function that ends this.
 */
export function feedWidgetsWhileOpen(): () => void {
  const followed = new Map<Entry['connection'], () => void>();
  const follow = () => {
    const wanted = AppState.currentState === 'active' && phone.hasWidgets() ? getMachines() : [];
    for (const [connection, stop] of followed) {
      if (wanted.some((entry) => entry.connection === connection)) continue;
      stop();
      followed.delete(connection);
    }
    for (const { machine, connection } of wanted) {
      if (followed.has(connection)) continue;
      const stopFeed = feed(connection, watchedFor(wantsOf(phone.widgetsThere(), machine.fingerprint)));
      const stop = connection.subscribe(() => askForWidgets(machine.fingerprint, connection));
      followed.set(connection, () => {
        stop();
        stopFeed();
      });
    }
  };
  const leave = () => {
    const machines = getMachines();
    const seen = machines.filter(({ machine, connection }) => keepSeen(machine.fingerprint, connection));
    // The next turn is counted from now, or comes at once when something is old. Every connection
    // hears the alerts, whatever else it was asked for.
    const now = Date.now();
    const isFresh = (time: number) => Math.abs(now - time) < FRESH_MS;
    phone.appLeft(
      machines.every(({ machine }) => isFresh(getReading(machine.fingerprint)?.time ?? 0)),
      machines.every(({ connection: { state } }) => isFresh(state.live.time - (state.ahead ?? Infinity))),
    );
    if (seen.length === 0) return;
    away.set(away.get().filter((id) => !seen.some(({ machine }) => machine.fingerprint === id)));
    tellAndroid().catch(console.warn);
  };
  follow();
  const stop = subscribeToMachines(follow);
  const subscription = AppState.addEventListener('change', (state) => {
    if (state === 'background') leave();
    follow();
  });
  return () => {
    stop();
    subscription.remove();
    for (const end of followed.values()) end();
  };
}

/** The task that Android starts from time to time, also after the app was swiped away. */
export async function readInBackground(about: About): Promise<void> {
  // The open app is connected and hears everything itself.
  if (AppState.currentState === 'active') return;
  try {
    await readForWidgets(about, (messages) => {
      // It was opened meanwhile. Then the bell says it.
      if (AppState.currentState === 'active') return;
      const names = new Map(getMachines().map(({ machine }) => [machine.fingerprint, machine.name]));
      const now = Date.now();
      for (const one of messages) {
        try {
          phone.showMessages([androidMessage(one, names.get(one.note.machine) ?? '', now)]);
        } catch (error) {
          // The others are shown all the same.
          console.warn(error);
        }
      }
    });
  } catch (error) {
    // Such as a full disk. The next turn comes all the same.
    console.warn(error);
  }
}

/** Once for each JavaScript, with or without a screen. */
export function startPhone(): void {
  for (const subscribe of [subscribeToMachines, subscribeToNotifications, subscribeToSettings]) subscribe(soon);
  // Timers rest while the app is not on the screen.
  AppState.addEventListener('change', (state) => {
    if (state === 'background' && timer !== undefined) tellAndroid().catch(console.warn);
  });
  phone.addListener('onIgnored', () => takeIgnored().catch(console.warn));
  takeIgnored().catch(console.warn);
  soon();
}
