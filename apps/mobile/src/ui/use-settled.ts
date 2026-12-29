import { useState } from 'react';
import type { State } from '@pocketop/client/connection.ts';

/**
 * Whether an empty list is the answer. The machine leaves an empty list out, so only values that
 * came a while after the screen began to watch can say that there is nothing.
 */
export function useSettled({ live }: State): boolean {
  const [first, setFirst] = useState(0);
  if (first === 0 && live.time > 0) setFirst(live.time);
  return first > 0 && live.time - first >= 2000;
}
