import type { Recording, RecordingValues, Status } from '@pocketop/protocol';

import { listed, periodMs } from './format.ts';

export type Field = keyof RecordingValues;

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

/** The sizes of the config file, such as `500MB`. Null when it is none. */
export function sizeBytes(text: string): number | null {
  const [, number, unit] = /^(\d+(?:\.\d+)?)\s*([KMGT]?B)$/.exec(text.trim()) ?? [];
  return number ? Number(number) * 1024 ** UNITS.indexOf(unit!) : null;
}

const KEPT: Field[] = ['keepRaw', 'keepMinute', 'keepQuarterHour', 'keepEvents', 'keepAlerts', 'maxSize'];

/** What would delete history for good, so that the screen asks before it is sent. */
export function shortened(before: RecordingValues, after: RecordingValues): Field[] {
  return KEPT.filter((field) => {
    const amount = field === 'maxSize' ? sizeBytes : periodMs;
    const [old, next] = [amount(before[field] as string), amount(after[field] as string)];
    return next !== null && (old === null || next < old);
  });
}

/** What can only be changed in the config file. */
export function isInFile({ inFile }: Recording, field: Field): boolean {
  const plain = (name: string) => name.replaceAll('_', '').toLowerCase();
  return inFile.some((name) => plain(name) === plain(field));
}

/** What a client has changed, so that it can be undone with `before`. */
export function changed({ values, before }: Recording): Field[] {
  return (Object.keys(values) as Field[]).filter((field) => values[field] !== before[field]);
}

const TIME = String.raw`([01]?\d|2[0-3]):[0-5]\d`;
const HOURS = new RegExp(String.raw`^(${TIME})\s*-\s*(${TIME})$`);

/** A time of day as `07:00`. Null when it is none. */
export function clockOf(text: string): string | null {
  return new RegExp(`^${TIME}$`).test(text.trim()) ? text.trim().padStart(5, '0') : null;
}

/** The times of a night in their order: noon to midnight, then on to noon. */
export function eveningFirst(times: readonly string[]): string[] {
  const at = (time: string) => `${time < '12' ? 1 : 0}${time}`;
  return [...new Set(times)].sort((a, b) => at(a).localeCompare(at(b)));
}

/** The two ends of `22:00-07:00`. Null without quiet hours. */
export function quietHoursOf(text: string | null): { from: string; until: string } | null {
  const [, from, , until] = HOURS.exec(text?.trim() ?? '') ?? [];
  return from && until ? { from: from.padStart(5, '0'), until: until.padStart(5, '0') } : null;
}

/**
 * How many minutes the clock on the wall of a machine is ahead of that of this phone. Null when an
 * older agent does not say its offset from UTC. Both offsets are those of `now`: when the two change
 * to summer time on other days, a time in between is an hour off.
 */
export function minutesAhead(utcOffset: number | null | undefined, now: number): number | null {
  if (typeof utcOffset !== 'number' || Math.abs(utcOffset) > 24 * 60) return null;
  return utcOffset + new Date(now).getTimezoneOffset();
}

/**
 * Whether a moment falls into the quiet hours of a machine whose clock is `ahead` of this phone by
 * so many minutes. The end is outside.
 */
export function isQuiet(hours: string | null, time: number, ahead: number): boolean {
  const found = quietHoursOf(hours);
  if (!found) return false;
  const date = new Date(time + ahead * 60_000);
  const at = `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
  const { from, until } = found;
  // The night goes over midnight.
  return from <= until ? at >= from && at < until : at >= from || at < until;
}

/** A string says what is wrong. The agent has the last word. */
export function recordingProblem(values: RecordingValues): string | null {
  const times: Field[] = ['everySystem', 'everyProcesses', ...KEPT.filter((field) => field !== 'maxSize')];
  for (const field of times) {
    const text = values[field] as string;
    if (periodMs(text) === null) return `“${text}” is no time. Write it like 30s, 5m, 2h or 1d.`;
  }
  if (sizeBytes(values.maxSize) === null) return `“${values.maxSize}” is no size. Write it like 500MB or 2GB.`;
  const [raw, minute, quarter] = [values.keepRaw, values.keepMinute, values.keepQuarterHour].map(periodMs);
  if (minute! < raw! || quarter! < minute!) return 'What has less detail must be kept at least as long.';
  const { quietHours } = values;
  const isHours = quietHours === null || HOURS.test(quietHours.trim());
  return isHours ? null : 'Write the quiet hours like 22:00-07:00.';
}

/** What comes with Pocketop, for a value that the config file has set to something else. */
export const COMES_WITH = {
  everySystem: '10s',
  everyProcesses: '30s',
  keepRaw: '2d',
  keepMinute: '14d',
  keepQuarterHour: '1y',
  keepEvents: '90d',
  keepAlerts: '1y',
  maxSize: '500MB',
} as const;

/** The seven things that can be turned off, in the order of the design. */
export const THINGS = [
  ['containers', 'containers'],
  ['processes', 'processes'],
  ['traffic', 'network use'],
  ['services', 'services'],
  ['ports', 'ports'],
  ['temperatures', 'temperatures'],
  ['gpus', 'graphics cards'],
] as const;

/** `Everything`, `Everything but containers`, and from three things that are off `4 of 7 things`. */
export function recordedName(values: RecordingValues): string {
  const off = THINGS.filter(([field]) => !values[field]).map(([, name]) => name);
  if (off.length > 2) return `${THINGS.length - off.length} of ${THINGS.length} things`;
  return off.length === 0 ? 'Everything' : `Everything but ${listed(off)}`;
}

/**
 * Whether a change of one time or size could delete something for good: the history there is older
 * than the new time, or larger than the new size. When in doubt, it does: without a status, with an
 * empty one because the agent could not look (even an empty history has a size), and for events and
 * alerts, whose age it does not say.
 */
export function deletes(
  field: Field,
  before: RecordingValues,
  next: string,
  there: Pick<Status, 'oldest' | 'databaseBytes'> | null,
  now: number,
): boolean {
  if (shortened(before, { ...before, [field]: next }).length === 0) return false;
  if (!there?.databaseBytes || field === 'keepEvents' || field === 'keepAlerts') return true;
  if (field === 'maxSize') return there.databaseBytes > sizeBytes(next)!;
  return there.oldest !== null && now - there.oldest > periodMs(next)!;
}

/** Why containers cannot be read, from the problems of the agent. Null when they can. */
export function containerProblem(problems: string[]): string | null {
  return problems.find((problem) => problem.startsWith('Cannot read all containers')) ?? null;
}

const DAY = 86_400_000;

/** How many whole years were recorded. An agent keeps a year of 365 days, so its oldest value is a little younger. */
export const yearsOf = (oldest: number | null, now: number): number =>
  oldest === null ? 0 : Math.floor((now - oldest + DAY) / (365 * DAY));
