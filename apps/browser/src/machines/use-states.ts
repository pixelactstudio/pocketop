// The states of all machines at once, for the pages that compare them.
import type { Watching } from '@pocketop/client/connection.ts';
import { useEffect } from 'react';

import type { Machine } from '../session.ts';
import { connectionOf, useNow } from '../use.ts';

/** Read once a second: with many machines, a draw for each update of each would be too much. */
export function useStates(machines: Machine[], needs: Watching) {
  const ids = machines.map((machine) => machine.id).join();
  useEffect(() => {
    const offs = ids.split(',').filter(Boolean).map((id) => {
      const connection = connectionOf(id);
      if (document.visibilityState === 'visible') connection.start();
      return connection.watch(needs);
    });
    return () => offs.forEach((off) => off());
    // The needs of a page do not change.
  }, [ids]);
  const now = useNow(1000);
  return { now, all: machines.map((machine) => ({ machine, connection: connectionOf(machine.id), state: connectionOf(machine.id).getState() })) };
}
