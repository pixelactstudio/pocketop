// What the screens of the alerts ask the machine, under one name each, so that they share the
// answers.
import { pastAlerts } from '@pocketop/client/events.ts';
import { readable } from '@pocketop/client/rules.ts';
import type { EventKind } from '@pocketop/protocol';

import { useScreen } from '../context.ts';
import { useAsk } from '../use.ts';

const DAY = 86_400_000;
/** Somebody else can change rules and receivers, and nothing says when. */
const OTHERS = 15_000;

export const ALERT_EVENTS: EventKind[] = ['alertFiring', 'alertResolved'];
export const MOST_EVENTS = 5000;

export function useRules() {
  const { connection, state } = useScreen();
  return useAsk('rules', () => connection.rules(), { version: state.edits, every: OTHERS });
}

export function useReceivers() {
  const { connection, state } = useScreen();
  return useAsk('receivers', () => connection.receivers(), { version: state.edits, every: OTHERS });
}

/** Undefined where the agent is too old to say, or has not yet. */
export function useRecording() {
  const { connection, state } = useScreen();
  const old = state.tooOldFor.includes('recording');
  return useAsk(old ? 'no recording' : 'recording', async () => (old ? null : connection.recording()), { every: OTHERS });
}

/** A change of what fires means that there are new events. */
const firingKey = (alerts: { since: number }[]) => alerts.map(({ since }) => since).join();

/** The alerts of the last days from their beginning to their end, the latest first. */
export function usePast(days: number) {
  const { connection, state, now } = useScreen();
  const events = useAsk(
    `alert events ${days} ${firingKey(state.alerts)}`,
    () => connection.events({ from: Date.now() - days * DAY, to: Date.now() }, MOST_EVENTS, ALERT_EVENTS),
    { every: 60_000 },
  );
  return {
    events,
    past: events.data && pastAlerts(events.data, state.alerts),
    now,
  };
}

/** Why the machine did not do something, in its words, for this page. */
export const said = (error: unknown): string =>
  readable(error instanceof Error ? error.message : String(error)).replace('this phone', 'this browser');
