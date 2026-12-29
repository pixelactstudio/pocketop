// What a page holds that its address does not say, such as the chip or the chosen row. Another
// density starts the activity anew. The JavaScript lives on then, so the pages that come back have
// it again.
import { useRoute } from 'expo-router';
import { useEffect, useState, type Dispatch, type SetStateAction } from 'react';

import phone from '../../modules/pocketop-phone';

/** By the key of the page. */
const kept = new Map<string, unknown>();

/**
 * Whether this activity came after one that started anew. Asked once, before any page is there: the
 * app gives out the same keys again after a real start, which must not find anything.
 */
export function useRestarted(): boolean {
  return useState(() => {
    const restarted = phone.restarted();
    if (!restarted) kept.clear();
    return restarted;
  })[0];
}

/** `useState` for what should still be there after that. */
export function useKept<T>(name: string, first: () => T): [T, Dispatch<SetStateAction<T>>] {
  const id = `${useRoute().key} ${name}`;
  const [value, setValue] = useState<T>(() => (kept.has(id) ? (kept.get(id) as T) : first()));
  useEffect(() => {
    kept.set(id, value);
  }, [id, value]);
  return [value, setValue];
}
