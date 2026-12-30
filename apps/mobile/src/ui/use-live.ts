// For pages that show live values: the page stays as it is, only the parts with numbers render
// again. A part with numbers calls `useMachineState(connection)`, the page uses these.
import { useIsFocused } from 'expo-router';
import { useEffect, useSyncExternalStore } from 'react';
import type { Alert, AlertRule, Needs } from '@pocketop/protocol';
import { testsOf } from '@pocketop/client/condition.ts';
import type { Connection, State } from '@pocketop/client/connection.ts';
import { needsOf } from '@pocketop/client/readings.ts';
import { presentText } from '@pocketop/client/watching.ts';

import { watchAWhile } from '../machines.ts';
import { useSettings } from '../settings.ts';

const nothing = () => () => {};

/** Streams these values while the screen is visible, without rendering anything. */
export function useWatch(connection: Connection, needs: Partial<Needs>): void {
  const focused = useIsFocused();
  useEffect(() => (focused ? watchAWhile(connection, needs) : undefined), [focused, connection, needs]);
}

/** Renders again only when what `pick` returns is something else, so it must not make new objects. */
export function usePick<T>(connection: Connection, pick: (state: State) => T): T {
  const focused = useIsFocused();
  return useSyncExternalStore(focused ? connection.subscribe : nothing, () => pick(connection.state));
}

const frames = new WeakMap<Connection, State>();

/**
 * The state without its values: it only changes with the connection, the rights and the version.
 * Its `live` is from the last such change, which is what a lost connection needs.
 */
export function useFrame(connection: Connection): State {
  const focused = useIsFocused();
  return useSyncExternalStore(focused ? connection.subscribe : nothing, () => {
    const now = connection.state;
    const before = frames.get(connection);
    const same =
      before &&
      before.status === now.status &&
      before.problem === now.problem &&
      before.permissions === now.permissions &&
      before.level === now.level &&
      before.tooOldFor === now.tooOldFor &&
      before.edits === now.edits &&
      // The first values make a page that was reading show something.
      (before.live.time === 0) === (now.live.time === 0);
    if (same) return before;
    frames.set(connection, now);
    return now;
  });
}

type Said = Pick<Alert, 'rule' | 'subject' | 'message'> & { to?: number | null };

/** These alerts, those that still fire with the values as they are now. Watches what that needs. */
export function usePresent<T extends Said>(connection: Connection, rules: AlertRule[] | null, alerts: readonly T[]): T[] {
  const { scale } = useSettings();
  const ruleOf = ({ rule, to }: Said) =>
    to == null ? rules?.find(({ settings }) => settings.name === rule) : undefined;
  useWatch(connection, needsOf(alerts.map((alert) => testsOf(ruleOf(alert)?.settings.when ?? ''))));
  // One string, so that only a change of what is said renders again.
  const texts = JSON.parse(
    usePick(connection, ({ live }) =>
      JSON.stringify(alerts.map((alert) => presentText(alert, ruleOf(alert), live, scale))),
    ),
  ) as string[];
  return alerts.map((alert, index) => ({ ...alert, message: texts[index]! }));
}

/**
 * Reads once what costs much to stream, such as the ports, each time the screen becomes visible:
 * watches it until it arrived. What was read stays in the live values.
 */
export function useOnce(connection: Connection, key: 'ports' | 'containers'): void {
  const focused = useIsFocused();
  useEffect(() => {
    if (!focused) return;
    const before = connection.state.live[key];
    const stop = connection.watch({ [key]: true });
    // After a change of what is watched, the machine sends everything again.
    const end = connection.subscribe(() => {
      if (connection.state.live[key] === before) return;
      stop();
      end();
    });
    return () => {
      stop();
      end();
    };
  }, [focused, connection, key]);
}
