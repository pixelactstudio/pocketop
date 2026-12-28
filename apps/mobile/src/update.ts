// Looks for a newer release while the app is open. It only asks GitHub where its latest release is,
// and sends nothing about this phone or its machines. The person starts the update.
import Constants from 'expo-constants';
import { AppState } from 'react-native';

import phone from '../modules/pocketop-phone/index.ts';
import { Kept } from './lib/storage.ts';
import {
  checkUpdate,
  isDue,
  isNightly,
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

/** The newer version, or null. Also null while the check is off. `line` is whether the first screen says it. */
export function useNewer(): { version: string | null; line: boolean } {
  const { updates } = useSettings();
  const update = useKept(kept);
  const version = updates ? offered(update.found, INSTALLED) : null;
  return { version, line: version !== null && version !== update.dismissed };
}

export function dismiss(version: string): void {
  kept.set({ ...kept.get(), dismissed: version });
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
    check().catch(console.warn);
    confirm();
  };
  look();
  const app = AppState.addEventListener('change', look);
  const update = phone.addListener('onUpdate', confirm);
  return () => {
    app.remove();
    update.remove();
  };
}
