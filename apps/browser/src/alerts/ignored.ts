// What this browser was told to ignore, as the app does for one phone. Kept in the browser only:
// rules fire and receivers get their messages all the same.
import { isAlert } from '@pocketop/client/check.ts';
import { broughtBack, type How, type Ignored, ignoring, isIgnored, stillIgnored } from '@pocketop/client/ignored.ts';
import type { Alert } from '@pocketop/protocol';
import { useSyncExternalStore } from 'react';

const KEY = 'pocketop-ignored';
const MOST = 200;
const listeners = new Set<() => void>();
let kept: Ignored[] | null = null;

const isKept = (one: unknown): one is Ignored => {
  if (!isAlert(one)) return false;
  const { machine, until } = one as unknown as Ignored;
  return typeof machine === 'string' && (until === 'change' || until === 'always' || Number.isFinite(until));
};

function read(): Ignored[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(list) ? list.filter(isKept) : [];
  } catch {
    return [];
  }
}

const get = (): Ignored[] => (kept ??= read());
const tell = () => listeners.forEach((listener) => listener());

function set(next: Ignored[]): void {
  kept = next.slice(0, MOST);
  // Without storage it lasts until the page is closed.
  try {
    localStorage.setItem(KEY, JSON.stringify(kept));
  } catch {}
  tell();
}

/** Another tab changed it. */
function changed(event: StorageEvent) {
  if (event.key !== KEY) return;
  kept = null;
  tell();
}

function subscribe(listener: () => void) {
  if (listeners.size === 0) addEventListener('storage', changed);
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) removeEventListener('storage', changed);
  };
}

export const useIgnored = (): Ignored[] => useSyncExternalStore(subscribe, get);

export const notIgnored = <T extends Alert>(ignored: Ignored[], machine: string, alerts: T[]): T[] =>
  ignored.length === 0 ? alerts : alerts.filter((alert) => !isIgnored(ignored, { ...alert, machine }, Date.now()));

/** The alerts of a machine that are still said loudly: in its row, at its tab and above its values. */
export const useShown = <T extends Alert>(machine: string, alerts: T[]): T[] => notIgnored(useIgnored(), machine, alerts);

export const ignoredOf = (ignored: Ignored[], machine: string): Ignored[] =>
  stillIgnored(ignored, Date.now()).filter((one) => one.machine === machine);

export const ignore = (machine: string, alert: Alert, how: How): void =>
  set(ignoring(get(), { ...alert, machine }, how, Date.now()));

export const bringBack = (machine: string, { rule, subject }: Pick<Alert, 'rule' | 'subject'>): void =>
  set(broughtBack(get(), { machine, rule, subject }));
