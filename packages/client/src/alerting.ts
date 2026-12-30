// What the screens about alerts and rules say and count, in the app and on the web page.
import type { AlertRule, Event, Severity } from '@pocketop/protocol';

import { clean, cleanText } from './check.ts';
import { limitOf, problemOf, same, testsOf, type Compare } from './condition.ts';
import { thingOf, type PastAlert } from './events.ts';
import { clock, date, dateAndYear, day, midnight, weekday } from './format.ts';
import { byArea, health, relevant, type Nearness } from './health.ts';
import type { IconName } from './icons.ts';
import type { Live } from './live.ts';
import type { By } from './measures.ts';
import { isQuiet, quietHoursOf } from './recording.ts';
import type { RuleForm } from './rules.ts';
import { saidOf, severalText, thingKey } from './said.ts';
import { metricOf } from './watching.ts';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

export const RANK: Record<Severity, number> = { critical: 2, warning: 1, info: 0 };

/** When the last alert was, on a machine where none fires. */
export function lastAlertText({ time, message }: Pick<Event, 'time' | 'message'>, now: number): string {
  const sameYear = new Date(time).getFullYear() === new Date(now).getFullYear();
  const at = midnight(time) === midnight(now) ? `at ${clock(time)}` : `on ${sameYear ? day(time) : dateAndYear(time)}`;
  return `The last one was ${at}, ${saidOf(cleanText(message, 200)).thing}`;
}

/** Several services that failed are said as one, "2 services failed", since the first of them. */
export function together(groups: readonly (readonly PastAlert[])[], worst: PastAlert): { word: string; since: number } | null {
  const alike = groups.filter(
    ([one]) => one!.rule === worst.rule && saidOf(one!.message).what === saidOf(worst.message).what,
  );
  const word = alike.length > 1 ? severalText(worst.message, alike.length) : null;
  return word ? { word, since: Math.min(...alike.flat().map(({ from }) => from)) } : null;
}

/**
 * The alert of a link among all alerts of its rule. `same` are all times of this rule and thing. A
 * link can carry the time since the condition held, and the rule fires only later, after as long as it
 * waits. So it is the first one that was not over then. Without a time, the one that fires.
 */
export function findAlert(past: readonly PastAlert[], rule: string, subject: string, at: number): { alert: PastAlert | undefined; same: PastAlert[] } {
  // A rule on memory has no subject, but its events name the thing of its message.
  const same = past.filter(
    (one) => one.rule === rule && (subject === '' || thingKey(one) === thingKey({ subject, message: '' })),
  );
  const own = same.filter((one) => subject === '' || one.subject === subject);
  const alert = at
    ? [...own].reverse().find(({ from, to }) => (to ?? Infinity) >= at && from - at < DAY)
    : own.find(({ to }) => to === null);
  return { alert, same };
}

/** Every rule that is on and about something that the machine has, one for each thing, the nearest first. */
export function healthNow(rules: AlertRule[], live: Live, alerts: Parameters<typeof health>[2]): Nearness[] {
  const has = { battery: live.batteries.length > 0, gpu: live.gpus.length > 0, temperature: live.temperatures.length > 0 };
  return byArea(health(relevant(rules, has), live, alerts));
}

/** The values that come nearest to the limit of a rule and have a history. Two rules on one thing count once. */
export function nearest(rules: AlertRule[], live: Live, most = 3): Nearness[] {
  const near: Nearness[] = [];
  for (const one of health(rules, live, [])) {
    const what = one.test?.what;
    if (!what || one.value === null || !metricOf(what) || what === 'battery.discharging') continue;
    if (near.some((other) => other.test!.what === what && same(other.name, one.name))) continue;
    near.push(one);
    if (near.length === most) break;
  }
  return near;
}

/** The value now of a rule that asks for a state, such as how many services have failed. */
export function stateText(state: string | null, value: number | null): string {
  if (value === null) return '–';
  if (state === 'service failed') return String(value);
  return value ? 'stopped' : 'running';
}

/** Where a rule comes from, in words. */
export const SOURCES: Record<string, string> = {
  preset: 'Comes with Pocketop',
  changed: 'Comes with Pocketop, changed',
  own: 'Your own rule',
  file: 'In the config file',
};

export const RULE_GROUPS = [
  { title: 'Your own', sources: ['own'] },
  { title: 'Come with Pocketop', sources: ['preset', 'changed'] },
  { title: 'In the config file', sources: ['file'] },
];

/** `10 on, 1 off`. */
export function onOffText(rules: readonly AlertRule[]): string {
  const on = rules.filter((rule) => rule.on).length;
  const off = rules.length - on;
  return [`${on} on`, off > 0 && `${off} off`].filter(Boolean).join(', ');
}

/** The sign of what a rule watches, by the first word of its condition. */
const SIGNS: Record<string, IconName> = {
  cpu: 'processor',
  memory: 'memory',
  swap: 'memory',
  disk: 'disk',
  network: 'network',
  temperature: 'heat',
  fan: 'heat',
  gpu: 'graphics',
  battery: 'battery',
  process: 'running',
  service: 'service',
  container: 'container',
};

export function signOf(when: string): IconName {
  const condition = testsOf(when);
  const word = (condition?.state ?? condition?.tests[0]?.what)?.split(/[. ]/)[0];
  return (word && SIGNS[word]) || 'rules';
}

export const SEVERITIES = [
  ['info', 'Listed last, waits for the end of the quiet hours'],
  ['warning', 'The usual one, waits for the end of the quiet hours'],
  ['critical', 'Listed first, is sent during the quiet hours too'],
] as const;

export type Target = {
  what: string;
  which: string;
  compare: Compare;
  /** Null for a state, and while the number is missing. */
  limit: number | null;
};

/** What the rule of a form watches. Null for a condition that is not understood here. */
export function targetOf({ simple, when }: Pick<RuleForm, 'simple' | 'when'>): Target | null {
  if (simple) {
    const { what, which, compare } = simple;
    const limit = what.includes(' ') || problemOf(simple) ? null : limitOf(simple);
    return { what, which: which.trim(), compare, limit };
  }
  const condition = testsOf(when);
  if (!condition) return null;
  const first = condition.tests[0];
  const what = condition.state ?? first!.what;
  return { what, which: condition.which, compare: first?.compare ?? '>', limit: first?.limit ?? null };
}

/** What starts and stops that a rule waits for, or null when it compares a number. */
export const startsOf = (what: string | undefined): 'containers' | 'services' | null =>
  what?.startsWith('container ') ? 'containers' : what?.startsWith('service ') ? 'services' : null;

/** What "What ran at …" names first. */
export function byOf(what: string | null): By {
  const area = what?.split('.')[0];
  if (area === 'memory' || area === 'swap') return 'memory';
  return area === 'disk' || area === 'network' ? area : 'cpu';
}

/** The time that a graph of an alert shows: the last day, or more around an alert that is longer ago. */
export function rangeOf({ from, to }: Pick<PastAlert, 'from' | 'to'>, now: number): { from: number; to: number } {
  const end = to === null ? now : Math.min(now, Math.round(to + (to - from) / 4 + HOUR));
  const length = end - from < 20 * HOUR ? DAY : Math.max(7 * DAY, Math.round((end - from) * 1.2));
  return { from: end - length, to: end };
}

/** The range cut into the times when one of these fired and those between, one after the other. */
export function firedParts(
  fired: readonly { from: number; to: number | null }[],
  range: { from: number; to: number },
): { from: number; to: number; state: 'running' | 'failed' }[] {
  const parts: { from: number; to: number; state: 'running' | 'failed' }[] = [];
  let end = range.from;
  for (const one of [...fired].sort((a, b) => a.from - b.from)) {
    const [from, to] = [Math.max(one.from, end), Math.min(one.to ?? range.to, range.to)];
    if (to <= from) continue;
    if (from > end) parts.push({ from: end, to: from, state: 'running' });
    parts.push({ from, to, state: 'failed' });
    end = to;
  }
  if (range.to > end) parts.push({ from: end, to: range.to, state: 'running' });
  return parts;
}

/**
 * When the machine told about an alert. It began before the rule fired, when the rule waits for a
 * while.
 */
export function toldAt(events: readonly Event[], alert: PastAlert, now: number): number {
  const told = events
    .filter(
      (event) =>
        event.kind === 'alertFiring' &&
        event.subject === alert.rule &&
        (event.about ?? thingOf(event.message)) === (alert.subject || thingOf(alert.message)) &&
        event.time >= alert.from &&
        event.time <= (alert.to ?? now),
    )
    .reduce((first, event) => Math.min(first, event.time), Infinity);
  return told === Infinity ? alert.from : told;
}

/**
 * Whether the message waited for the end of the quiet hours, so that no time stands for it. They
 * follow the clock on the wall of the machine. Where the hours or that clock are unknown, it may
 * have waited.
 */
export function waited(severity: Severity, hours: string | null | undefined, time: number, ahead: number | null): boolean {
  return severity !== 'critical' && (hours === undefined || (hours !== null && (ahead === null || isQuiet(hours, time, ahead))));
}

/** `14:02` today, `Sun 14:02` in the last days, else `3 Dec 14:02`. */
export function toldText(time: number, now: number): string {
  if (midnight(time) === midnight(now)) return clock(time);
  return `${time > midnight(now, -6) ? weekday(time) : date(time)} ${clock(time)}`;
}

/** `22:00 to 07:00`, or `None`. */
export function quietText(hours: string | null): string {
  const found = quietHoursOf(hours);
  return found ? `${found.from} to ${found.until}` : (hours ?? 'None');
}

/** The rules that send to one receiver, those that are on. */
export const rulesTo = (rules: readonly AlertRule[], receiver: string): string[] =>
  rules.filter(({ on, goesTo }) => on && goesTo.includes(receiver)).map(({ settings }) => clean(settings.name));
