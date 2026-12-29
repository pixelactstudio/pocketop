import { when, type Scale } from '@pocketop/client/format.ts';

export type Settings = {
  theme: 'system' | 'light' | 'dark';
  scale: Scale;
  cost: {
    /** Without it, no money stands anywhere in the app. */
    on: boolean;
    /** For one kWh. Kept while the cost is off. */
    price: number | null;
    currency: string;
  };
  /** Ask for the fingerprint at the start. */
  lock: boolean;
  /** And again after so many minutes away. */
  lockAfter: LockAfter;
  /** No picture in the recent apps. Only counts while the lock is on. */
  hide: boolean;
  tell: Tell;
  /** How often to read the values of the widgets in the background, in minutes. Not the alerts. */
  every: Every;
  /** Do not let the screen turn off while a page with live values is open. */
  awake: boolean;
  /** Ask GitHub once a day whether there is a newer version. */
  updates: boolean;
  /** The first pages were seen. */
  welcomed: boolean;
};

/** Which alerts this phone tells by itself. The others keep what was chosen while `on` is false. */
export type Tell = {
  on: boolean;
  critical: boolean;
  warnings: boolean;
  /** Only by the rule that comes with Pocketop. */
  services: boolean;
  ended: boolean;
};

/** Zero is at once. */
export const LOCK_AFTER = [0, 1, 5, 15, 60] as const;
export type LockAfter = (typeof LOCK_AFTER)[number];

/** Android allows no more than every 15 minutes. Zero is only when the app is opened. */
export const EVERY = [15, 30, 60, 180, 0] as const;
export type Every = (typeof EVERY)[number];

export const CURRENCIES = ['€', '$', '£', 'CHF', 'kr'];

export const DEFAULTS: Settings = {
  theme: 'system',
  scale: 'C',
  cost: { on: false, price: null, currency: '€' },
  lock: false,
  lockAfter: 1,
  hide: true,
  every: 15,
  tell: { on: true, critical: true, warnings: false, services: false, ended: false },
  awake: false,
  updates: true,
  welcomed: false,
};

/** Keeps every setting that has the expected form. */
export function checkSettings(value: unknown): Settings {
  const saved = fields(value);
  const [cost, tell] = [fields(saved.cost), fields(saved.tell)];
  const flag = (value: unknown, otherwise: boolean) => (typeof value === 'boolean' ? value : otherwise);
  const { price, currency } = cost;
  const one = <T>(options: readonly T[], value: unknown, otherwise: T) => options.find((option) => option === value) ?? otherwise;
  const isPrice = typeof price === 'number' && Number.isFinite(price) && price > 0;
  return {
    theme: saved.theme === 'light' || saved.theme === 'dark' ? saved.theme : DEFAULTS.theme,
    scale: saved.scale === 'F' ? 'F' : 'C',
    cost: {
      on: flag(cost.on, false) && isPrice,
      price: isPrice ? price : null,
      currency: typeof currency === 'string' && currency ? currency.slice(0, 8) : DEFAULTS.cost.currency,
    },
    lock: flag(saved.lock, DEFAULTS.lock),
    lockAfter: one(LOCK_AFTER, saved.lockAfter, DEFAULTS.lockAfter),
    hide: flag(saved.hide, DEFAULTS.hide),
    every: one(EVERY, saved.every, DEFAULTS.every),
    tell: {
      on: flag(tell.on, DEFAULTS.tell.on),
      critical: flag(tell.critical, DEFAULTS.tell.critical),
      warnings: flag(tell.warnings, DEFAULTS.tell.warnings),
      services: flag(tell.services, DEFAULTS.tell.services),
      ended: flag(tell.ended, DEFAULTS.tell.ended),
    },
    awake: flag(saved.awake, DEFAULTS.awake),
    updates: flag(saved.updates, DEFAULTS.updates),
    welcomed: flag(saved.welcomed, DEFAULTS.welcomed),
  };
}

function fields(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
}

/** For the choice: `Every 15 minutes`. */
export const everyTitle = (every: Every): string =>
  every === 0 ? 'Only when I open the app' : `Every ${everyWords(every).every}`;

/** In a sentence: `15 minutes`, or `hour` after "every" and "an hour" after "up to". */
export function everyWords(every: Exclude<Every, 0>): { every: string; upTo: string } {
  if (every === 60) return { every: 'hour', upTo: 'an hour' };
  const words = every < 60 ? `${every} minutes` : `${every / 60} hours`;
  return { every: words, upTo: words };
}

/**
 * The line below "Widgets" in the settings: `Read every 15 minutes`. `held` and `last` are from
 * `background()` of the phone. With `held`, it is a warning: `Last read 05:10, later than chosen`.
 */
export function widgetsRead(every: Every, held: 'restricted' | 'late' | null, last: number | null, now: number): string {
  if (held !== null && every !== 0) {
    // The open app reads as well, and then the last time says nothing about the background.
    if (last !== null && now - last > every * 60_000) return `Last read ${when(last, now)}, later than chosen`;
    return held === 'late' ? 'Read later than chosen' : 'The phone does not let it read';
  }
  const title = everyTitle(every);
  return `Read ${title[0]!.toLowerCase()}${title.slice(1)}`;
}

/**
 * What the page Widgets says above the choices while the readings are held back. Null when nothing is
 * late, because nothing is read by itself. `gap` is from `background()` of the phone, and `tells` is
 * whether this phone shows notifications.
 */
export function heldWords(held: 'restricted' | 'late', every: Every, gap: number | null, tells: boolean) {
  const what = 'In the settings of the phone, open Battery and choose Unrestricted. On a Samsung, look under Sleeping apps too.';
  if (held === 'restricted') {
    const why =
      'Pocketop is set to Restricted in the settings of the phone, so widgets are only read while the app is open. No notifications arrive either.';
    return { title: 'The phone does not let it read', texts: [why, what] };
  }
  if (every === 0) return null;
  const since =
    gap !== null
      ? `By day, the last readings came up to ${apart(gap)} apart, but every ${everyWords(every).every} is chosen.`
      : `${everyTitle(every)} is chosen, but the readings come later.`;
  const why = `${since} It seems that the phone holds Pocketop back to save battery.${tells ? ' Notifications come late too.' : ''}`;
  return { title: 'Read later than chosen', texts: [why, what] };
}

/** `50 minutes`, or from an hour and a half on `4 hours`. */
const apart = (gap: number): string =>
  gap < 90 * 60_000 ? `${Math.round(gap / 60_000)} minutes` : `${Math.round(gap / 3_600_000)} hours`;

/** When the app is locked again: `After 5 minutes`. */
export function lockTitle(after: LockAfter): string {
  if (after === 0) return 'At once';
  return after === 60 ? 'After 1 hour' : `After ${after} minute${after === 1 ? '' : 's'}`;
}

/** The line below "Lock" in the settings. */
export function locksWhen({ lock, lockAfter }: Settings, canLock: boolean): string {
  return !canLock ? 'This phone has no screen lock' : lock ? lockTitle(lockAfter) : 'Off';
}

/** A price as typed, also with a comma. Null when it is none. */
export function priceOf(text: string): number | null {
  const value = text.trim().replace(',', '.');
  return /^\d+(\.\d+)?$/.test(value) && Number(value) > 0 && Number(value) < 1e6 ? Number(value) : null;
}

/** What one kWh costs, or null while the cost is off. Then no money may be shown. */
export function costOf({ cost }: Settings): { price: number; currency: string } | null {
  return cost.on && cost.price !== null ? { price: cost.price, currency: cost.currency } : null;
}

/** The line below "Notifications" in the settings: `Of critical alerts`. */
export function tellsWhat({ on, critical, warnings, services }: Tell): string {
  const names = [critical && 'critical alerts', warnings && 'warnings', services && 'failed services'];
  const chosen = names.filter((name) => name !== false);
  if (!on || chosen.length === 0) return 'Off';
  return `Of ${chosen.length > 1 ? `${chosen.slice(0, -1).join(', ')} and ` : ''}${chosen.at(-1)}`;
}
