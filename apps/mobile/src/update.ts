// Looks for a newer release while the app is open. It only asks GitHub where its latest release is,
// and sends nothing about this phone or its machines. The person starts the update, which goes on in
// Kotlin whatever happens to the pages.
import Constants from 'expo-constants';
import { useSyncExternalStore } from 'react';
import { AppState } from 'react-native';

import phone, { type Updating } from '../modules/pocketop-phone/index.ts';
import { Kept } from './lib/storage.ts';
import {
  checkUpdate,
  isDue,
  isNightly,
  isUpdated,
  lineOf,
  lookUp,
  NIGHTLY_VERSION,
  offered,
  RELEASES,
  versionFrom,
  versionIn,
} from './lib/update.ts';
import { askWhenOpen } from './open.ts';
import { getSettings, useSettings } from './settings.ts';
import { storage, useKept } from './storage.ts';

export const INSTALLED = Constants.expoConfig?.version ?? '';

const kept = new Kept(storage, 'update', checkUpdate);
let asking: Promise<boolean> | null = null;

/** The newer version, or null. Also null while the check is off. */
export function useNewer(): string | null {
  const { updates } = useSettings();
  const { found } = useKept(kept);
  return updates ? offered(found, INSTALLED) : null;
}

function followUpdating(listener: () => void): () => void {
  const update = phone.addListener('onUpdate', listener);
  const app = AppState.addEventListener('change', listener);
  return () => {
    update.remove();
    app.remove();
  };
}

/** How far the update is, or why the last one did not happen. */
export function useUpdating(): Updating {
  // As text, because Kotlin answers with another object each time.
  return JSON.parse(useSyncExternalStore(followUpdating, () => JSON.stringify(phone.updating()))) as Updating;
}

/** What the first screen says about updates. */
export function useUpdateLine(): { text: string; isUpdated: boolean; close: (() => void) | null } | null {
  const update = useKept(kept);
  const newer = useNewer();
  const line = lineOf(useUpdating(), newer, update, INSTALLED);
  if (!line) return null;
  const close = () =>
    // A version that came after this one is another line.
    kept.set(line.isUpdated ? { ...kept.get(), installed: INSTALLED } : { ...kept.get(), dismissed: newer });
  return { text: line.text, isUpdated: line.isUpdated, close: line.closes ? close : null };
}

/** An update waits until Android lets this app install apps. */
export const useRefused = (): boolean => useKept(kept).wanted !== null;

/** Without the permission for it, this opens the settings of Android first, and goes on after that. */
export function startUpdate(version: string): void {
  const allowed = phone.canInstall();
  // Kept, because Android can end the app when the permission changes.
  kept.set({ ...kept.get(), installed: INSTALLED, dismissed: null, wanted: allowed ? null : version });
  if (allowed) phone.update(version);
  else phone.openInstallSettings();
}

function goOn(): void {
  const { wanted } = kept.get();
  if (wanted === null || !phone.canInstall()) return;
  kept.set({ ...kept.get(), wanted: null });
  if (offered(wanted, INSTALLED)) phone.update(wanted);
}

async function latest(): Promise<string | null> {
  const nightly = isNightly(INSTALLED);
  const limit = new AbortController();
  const timer = setTimeout(() => limit.abort(), 15_000);
  try {
    // Without credentials, so that no cookie of GitHub goes back with the next time.
    const response = await fetch(nightly ? NIGHTLY_VERSION : `${RELEASES}/latest`, {
      method: nightly ? 'GET' : 'HEAD',
      credentials: 'omit',
      signal: limit.signal,
    });
    if (!response.ok) throw new Error(`${response.status}`);
    return nightly ? versionIn(await response.text()) : versionFrom(response.url);
  } finally {
    clearTimeout(timer);
  }
}

/** True when GitHub did not answer. `byHand` does not wait for the next day. */
export function check(byHand = false): Promise<boolean> {
  if (!getSettings().updates || (!byHand && !isDue(kept.get(), Date.now()))) return Promise.resolve(false);
  asking ??= lookUp(kept.get(), latest, Date.now())
    .then(({ kept: { next, found }, failed }) => {
      // The line may have been closed meanwhile.
      kept.set({ ...kept.get(), next, found });
      return failed;
    })
    .finally(() => {
      asking = null;
    });
  return asking;
}

/**
 * Checks when the app is open or comes to the front. It also opens the dialog of Android once a
 * download is ready, never over the lock.
 */
export function updateWhileOpen(): () => void {
  let asked = false;
  const confirm = () => {
    if (phone.updating().step !== 'confirm') asked = false;
    else if (!asked && AppState.currentState === 'active') {
      askWhenOpen(() => {
        asked = true;
        // False when the app has left the screen meanwhile. Then the next return tries again.
        phone.confirmUpdate().then((shown) => (asked = shown), console.warn);
      });
    }
  };
  const look = () => {
    if (AppState.currentState !== 'active') return;
    goOn();
    check().catch(console.warn);
    confirm();
  };
  // Before the first check, which makes it look like an app that was there before.
  if (!isUpdated(kept.get(), INSTALLED)) kept.set({ ...kept.get(), installed: INSTALLED });
  look();
  const app = AppState.addEventListener('change', look);
  const update = phone.addListener('onUpdate', confirm);
  return () => {
    app.remove();
    update.remove();
  };
}
