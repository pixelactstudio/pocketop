import { Connection, Disconnected, type Watching } from '@pocketop/client/connection.ts';
import { type RefObject, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';

import { connectionTo } from './connections.ts';
import { session, tokenNow } from './login.ts';

export const connectionOf = (id: string): Connection => connectionTo(id, tokenNow, session.ended);

export const useSession = () => useSyncExternalStore(session.subscribe, session.get);

/** The connection of a machine, started, with `needs` streaming while the screen is there. */
export function useMachine(id: string, needs: Watching) {
  const connection = connectionOf(id);
  useEffect(() => {
    if (document.visibilityState === 'visible') connection.start();
    return connection.watch(needs);
    // The needs of a screen do not change.
  }, [connection]);
  return { connection, state: useSyncExternalStore(connection.subscribe, connection.getState) };
}

/** Asks the machine while it is online, and again every `every` milliseconds. */
export function useAnswer<T>(key: string, online: boolean, ask: () => Promise<T>, every = 0) {
  const [answer, setAnswer] = useState<{ key: string; data?: T; failed: string | null }>({ key, failed: null });
  const latest = useRef(ask);
  latest.current = ask;
  useEffect(() => {
    if (!online) return;
    let isGone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const run = () =>
      latest
        .current()
        .then(
          (data) => isGone || setAnswer({ key, data, failed: null }),
          (error: unknown) => {
            if (isGone || error instanceof Disconnected) return;
            const failed = error instanceof Error ? error.message : String(error);
            setAnswer((before) => ({ key, data: before.key === key ? before.data : undefined, failed }));
          },
        )
        .finally(() => {
          if (!isGone && every) timer = setTimeout(run, every);
        });
    void run();
    return () => {
      isGone = true;
      clearTimeout(timer);
    };
  }, [key, online, every]);
  return answer.key === key ? answer : { key, data: undefined, failed: null };
}

// The system and kernel stay true while the server is away, also on a screen that opens then.
const statuses = new WeakMap<Connection, Awaited<ReturnType<Connection['status']>>>();

export function useStatus(connection: Connection, online: boolean) {
  const { data } = useAnswer('status', online, () => connection.status());
  if (data) statuses.set(connection, data);
  return data ?? statuses.get(connection);
}

/** The time of this computer, anew every `every` milliseconds. */
export function useNow(every: number): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), every);
    return () => clearInterval(timer);
  }, [every]);
  return now;
}

/** The width of an element, and 0 while it is not shown. */
export function useWidth<T extends Element>(): [RefObject<T | null>, number] {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const watch = new ResizeObserver(() => setWidth(element.clientWidth));
    watch.observe(element);
    setWidth(element.clientWidth);
    return () => watch.disconnect();
  }, []);
  return [ref, width];
}

export function useTitle(title: string): void {
  useEffect(() => {
    document.title = `${title} · Pocketop`;
  }, [title]);
}
