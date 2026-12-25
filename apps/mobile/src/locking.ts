// Whether the app is locked, which Kotlin decides: see Lock.kt of modules/pocketop-phone.
import { useSyncExternalStore } from 'react';

import phone from '../modules/pocketop-phone/index.ts';
import { hides } from './lib/settings.ts';
import { getSettings } from './settings.ts';

// Before anything is drawn. The settings are read at once, so there is no moment without an answer.
{
  const settings = getSettings();
  phone.startLock(settings.lock, settings.lockAfter, hides(settings));
}

export const isLocked = (): boolean => phone.isLocked();

function subscribe(listener: () => void): () => void {
  const subscription = phone.addListener('onLock', listener);
  return () => subscription.remove();
}

/**
 * For what a page shows or does by itself. The pages stay as they are below the lock, but a window
 * that opens now would lie above it.
 */
export function useLocked(): boolean {
  return useSyncExternalStore(subscribe, isLocked);
}
