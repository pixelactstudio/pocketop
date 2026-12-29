// What a page holds that its address does not say, such as the chip or the chosen row. Another
// density starts the activity anew. The JavaScript lives on then, so the pages that come back have
// it again.
import { useRoute, type useNavigationContainerRef } from 'expo-router';
import { useEffect, useState, type Dispatch, type SetStateAction } from 'react';

import phone from '../../modules/pocketop-phone';
import { Kept } from '../lib/kept.ts';

export const kept = new Kept<NonNullable<ReturnType<ReturnType<typeof useNavigationContainerRef>['getRootState']>>>();

/** Once, before any page is there: the app gives out the same keys again after a real start. */
export function useStartKept(): void {
  useState(() => kept.start(phone.restarted()));
}

/** `useState` for what should still be there after that. */
export function useKept<T>(name: string, first: () => T): [T, Dispatch<SetStateAction<T>>] {
  const id = `${useRoute().key} ${name}`;
  const [value, setValue] = useState<T>(() => kept.value(id, first));
  useEffect(() => kept.keep(id, value), [id, value]);
  return [value, setValue];
}

/** For parts of a page that are left: they start anew, also after that. */
export function useForget(): (...names: string[]) => void {
  const { key } = useRoute();
  return (...names) => names.forEach((name) => kept.forget(`${key} ${name}`));
}
