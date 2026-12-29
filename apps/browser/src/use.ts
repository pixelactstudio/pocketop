import { repeated } from '@pocketop/client/said.ts';
import { Connection, Disconnected, type Watching } from '@pocketop/client/connection.ts';
import { type RefObject, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';

import { notIgnored, useIgnored } from './alerts/ignored.ts';
import { connectionTo } from './connections.ts';
import { useScreen } from './context.ts';
import { session, tokenNow } from './login.ts';
import type { Machine } from './session.ts';
import { worst } from './words.ts';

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

/** How many alerts fire on all machines, counted as the tab of a machine does, and whether one is critical. */
export function useFiringAlerts(machines: Machine[]): { count: number; critical: boolean } {
  const ignored = useIgnored();
  const ids = machines.map((machine) => machine.id).join();
  const connections = useMemo(() => ids.split(',').filter(Boolean).map(connectionOf), [ids]);
  useEffect(() => {
    const offs = connections.map((connection) => {
      if (document.visibilityState === 'visible') connection.start();
      // Alerts come with every update, whatever is watched.
      return connection.watch({});
    });
    return () => offs.forEach((off) => off());
  }, [connections]);
  const subscribe = useCallback(
    (changed: () => void) => {
      const offs = connections.map((connection) => connection.subscribe(changed));
      return () => offs.forEach((off) => off());
    },
    [connections],
  );
  // A string, so that only a change of what is shown draws again.
  const found = useSyncExternalStore(subscribe, () => {
    const shown = connections.map((connection, index) => {
      const { status, alerts } = connection.getState();
      return status === 'online' ? notIgnored(ignored, machines[index]!.id, alerts) : [];
    });
    const count = shown.reduce((sum, alerts) => sum + repeated(alerts).length, 0);
    return `${count} ${shown.some((alerts) => worst(alerts)?.severity === 'critical')}`;
  });
  const [count, critical] = found.split(' ');
  return { count: Number(count), critical: critical === 'true' };
}

// The answers of each machine stay, so that going back shows them at once. Bounded, as a history
// is large.
const kept = new WeakMap<object, Map<string, unknown>>();
const MOST_KEPT = 40;

function keep(of: object, key: string, data: unknown): void {
  let answers = kept.get(of);
  if (!answers) kept.set(of, (answers = new Map()));
  answers.delete(key);
  answers.set(key, data);
  if (answers.size > MOST_KEPT) answers.delete(answers.keys().next().value!);
}

export type Asked<T> = {
  /** Undefined until the first answer. */
  data: T | undefined;
  /** Why the latest try failed, or null. */
  failed: string | null;
  /** Asks again. */
  reload: () => void;
};

/**
 * Asks the machine while it is online, and again every `every` milliseconds. `key` names what is
 * asked, not when. A new `version` asks again and keeps what is shown. With `of`, answers stay for
 * the next screen that asks the same.
 */
export function useAnswer<T>(
  key: string,
  online: boolean,
  ask: () => Promise<T>,
  every = 0,
  of?: object,
  version = 0,
): Asked<T> {
  const [answer, setAnswer] = useState<{ key: string; data?: T; failed: string | null }>({ key, failed: null });
  const [turn, setTurn] = useState(0);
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
          (data) => {
            if (of) keep(of, key, data);
            if (!isGone) setAnswer({ key, data, failed: null });
          },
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
  }, [key, online, every, version, turn]);
  const reload = useCallback(() => {
    setAnswer((before) => ({ ...before, failed: null }));
    setTurn((before) => before + 1);
  }, []);
  const isThis = answer.key === key;
  const data = isThis && answer.data !== undefined ? answer.data : (of && (kept.get(of)?.get(key) as T | undefined));
  return { data, failed: isThis ? answer.failed : null, reload };
}

/** A one-time question about the machine of this screen, such as `useAsk('services', ...)`. */
export function useAsk<T>(key: string, ask: () => Promise<T>, { every = 0, version = 0 } = {}): Asked<T> {
  const { connection, online } = useScreen();
  return useAnswer(key, online, ask, every, connection, version);
}

/** Streams more than the frame does while this screen is there. */
export function useWatch(needs: Watching): void {
  const { connection } = useScreen();
  useEffect(() => connection.watch(needs), [connection, JSON.stringify(needs)]);
}

/** Without a connection, such as on a page of no machine, there is none. */
export const useStatus = (connection: Connection | null, online: boolean) =>
  useAnswer(connection ? 'status' : '', online && !!connection, () => connection!.status(), 0, connection ?? undefined).data;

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
