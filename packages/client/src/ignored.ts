// What somebody does not want to be told about on this device. Only this device knows: rules fire and
// receivers get their messages all the same.
import type { Alert, Severity } from '@pocketop/protocol';

import { unitName } from './said.ts';

const DAY = 86_400_000;
const RANK: Record<string, number> = { info: 0, warning: 1, critical: 2 };

export type Ignored = Alert & {
  /** Which machine, in whatever way the device names it. */
  machine: string;
  /** Until this moment, until it ends or gets worse, or always. */
  until: number | 'change' | 'always';
};

/** An alert of a machine that can be ignored. */
export type Ignorable = Alert & {
  machine: string;
  /** When it was over. Null or missing while it fires. */
  ended?: number | null;
};

export type How = 'change' | 'day' | 'always';

type Key = Pick<Ignored, 'machine' | 'rule' | 'subject'>;

export const isWorse = (now: Severity, before: Severity | null): boolean =>
  (RANK[now] ?? 0) > (before === null ? -1 : (RANK[before] ?? 0));

/** Also another run of the same service, which systemd gives a name of its own. */
export const isAlike = (a: Key, b: Key): boolean =>
  a.machine === b.machine && a.rule === b.rule && unitName(a.subject) === unitName(b.subject);

export function isIgnored(ignored: readonly Ignored[], one: Ignorable, now: number): boolean {
  return ignored.some((other) => {
    if (!isAlike(other, one)) return false;
    if (other.until === 'always') return true;
    // Those before it stand in the same row, so they go with it.
    if (other.until === 'change') return one.since <= other.since && !isWorse(one.severity, other.severity);
    return now < other.until;
  });
}

/** `day` is 24 hours from now. What has ended can only be ignored always. */
export function ignoring(ignored: readonly Ignored[], one: Ignorable, how: How, now: number): Ignored[] {
  const { machine, rule, subject, severity, message, since, ended } = one;
  const until = how === 'day' ? now + DAY : (ended ?? null) === null ? how : 'always';
  return [{ machine, rule, subject, severity, message, since, until }, ...ignored.filter((other) => !isAlike(other, one))];
}

/** For "Bring back", and to undo `ignoring`. */
export const broughtBack = (ignored: readonly Ignored[], key: Key): Ignored[] =>
  ignored.filter((one) => !isAlike(one, key));

/** What is still ignored, without what had its day. */
export const stillIgnored = (ignored: readonly Ignored[], now: number): Ignored[] =>
  ignored.filter(({ until }) => typeof until !== 'number' || until > now);
