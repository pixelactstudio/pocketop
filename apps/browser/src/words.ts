// Why a connection shows no live values, in the words of this page. `state.problem` has those of
// the phone.
import type { State } from '@pocketop/client/connection.ts';

export type Trouble = 'connecting' | 'stopped' | 'failed' | 'limit' | 'unknown' | 'login';

/** Null while the values are live. */
export function troubleOf({ status, tried, ahead }: Pick<State, 'status' | 'tried' | 'ahead'>): Trouble | null {
  // Until the first update after `welcome`, what is on the screen is from the connection before.
  if (status === 'online') return ahead === null ? 'connecting' : null;
  if (status !== 'offline' && status !== 'refused') return 'connecting';
  const reason = tried.at(-1)?.reason;
  if (reason === 'network') return 'stopped';
  return reason === 'limit' || reason === 'unknown' || reason === 'login' ? reason : 'failed';
}

export const TROUBLE: Record<Trouble, { short: string; title: string; help: string }> = {
  connecting: { short: 'Connecting', title: 'Connecting', help: '' },
  stopped: {
    short: 'Offline',
    title: 'Pocketop web does not answer',
    help: 'Run `pocketop web` on the computer again. This page comes back by itself.',
  },
  failed: {
    short: 'No answer',
    title: 'Pocketop could not open this computer',
    help: 'Look at the terminal where `pocketop web` runs. Then try again.',
  },
  limit: {
    short: 'Too many pages',
    title: 'Too many pages are open',
    help: 'Close other Pocketop tabs. This page tries again in a minute.',
  },
  unknown: { short: 'Unknown', title: 'There is no machine with this name', help: '' },
  login: { short: 'Signed out', title: 'You are signed out', help: 'Run `pocketop web` on the computer and open the new link.' },
};

/** The alert that a machine shows: the worst one that says more than an info. */
export const worst = <T extends { severity: string }>(alerts: readonly T[]) =>
  (alerts.find(({ severity }) => severity === 'critical') ?? alerts.find(({ severity }) => severity === 'warning')) as
    | (T & { severity: 'critical' | 'warning' })
    | undefined;
