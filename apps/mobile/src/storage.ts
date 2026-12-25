// Files in the private folder of the app. They hold what SecureStore is too small and too slow for,
// and work without a screen.
import { File, Paths } from 'expo-file-system';
import { useSyncExternalStore } from 'react';

import type { Kept, Storage } from './lib/storage.ts';

const file = (name: string) => new File(Paths.document, name);

export const storage: Storage = {
  read(name) {
    // Without the first one, the app was ended while it replaced it. Then the new one is complete.
    for (const one of [file(`${name}.json`), file(`${name}.new`)]) {
      try {
        if (one.exists) return one.textSync();
      } catch {
        // Cannot be read, which is as if it was not there.
      }
    }
    return null;
  },
  write(name, text) {
    const next = file(`${name}.new`);
    next.writeSync(text);
    next.moveSync(file(`${name}.json`), { overwrite: true });
  },
  remove(name) {
    for (const one of [file(`${name}.json`), file(`${name}.new`)]) if (one.exists) one.delete();
  },
};

export function useKept<T>(kept: Kept<T>): T {
  return useSyncExternalStore(kept.subscribe, kept.get);
}
