import type { Recording, RecordingValues, Status } from '@pocketop/protocol';

import { clean } from './check.ts';
import { capacity, date, dateAndYear, listed, period, periodMs, size } from './format.ts';
import type { IconName } from './icons.ts';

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

const CENTURY = 100 * 365 * 86_400_000;

/** The smallest and the largest that the agent takes, in milliseconds or bytes. */
const LIMITS: Partial<Record<Amount, [number, number]>> = {
  everySystem: [1_000, 600_000],
  everyProcesses: [1_000, 3_600_000],
  keepQuarterHour: [0, CENTURY],
  keepEvents: [0, CENTURY],
  keepAlerts: [0, CENTURY],
  maxSize: [10 * 1024 ** 2, Infinity],
};

/** A string says what is wrong. The agent has the last word. */
export function recordingProblem(values: RecordingValues): string | null {
  const times: Field[] = ['everySystem', 'everyProcesses', ...KEPT.filter((field) => field !== 'maxSize')];
  for (const field of times) {
    const text = values[field] as string;
    if (periodMs(text) === null) return `“${text}” is no time. Write it like 30s, 5m, 2h or 1d.`;
  }
  if (sizeBytes(values.maxSize) === null) return `“${values.maxSize}” is no size. Write it like 500MB or 2GB.`;
  for (const [field, [smallest, largest]] of Object.entries(LIMITS) as [Amount, [number, number]][]) {
    const amount = amountOf(field, values[field])!;
    if (amount < smallest || amount > largest) return `${amountName(field, values)}: ${limitsOf(field, values).toLowerCase()}.`;
  }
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

export type Kept = 'maxSize' | 'keepRaw' | 'keepMinute' | 'keepQuarterHour' | 'keepEvents' | 'keepAlerts';
export type Amount = Kept | 'everySystem' | 'everyProcesses';
export type Thing = (typeof THINGS)[number][0];

/** What is kept, and how often it reads, in the order of the screens. */
export const KEEPS: Kept[] = ['maxSize', 'keepRaw', 'keepMinute', 'keepQuarterHour', 'keepEvents', 'keepAlerts'];
export const READS: Amount[] = ['everySystem', 'everyProcesses'];

/** The times and sizes that are offered to choose. */
export const STEPS: Record<Amount, string[]> = {
  maxSize: ['200MB', '500MB', '1GB', '2GB', '5GB'],
  keepRaw: ['1d', '2d', '7d', '14d'],
  keepMinute: ['7d', '14d', '30d', '90d', '1y'],
  keepQuarterHour: ['90d', '1y', '2y', '5y', '10y'],
  keepEvents: ['30d', '90d', '1y', '2y', '5y'],
  keepAlerts: ['30d', '90d', '1y', '2y', '5y'],
  everySystem: ['1s', '5s', '10s', '30s', '1m'],
  everyProcesses: ['10s', '30s', '1m', '5m'],
};

export const amountOf = (field: Amount, text: string): number | null => (field === 'maxSize' ? sizeBytes(text) : periodMs(text));

/** `500 MB`, `14 days`. */
export function amountText(field: Amount, text: string): string {
  const bytes = field === 'maxSize' ? sizeBytes(text) : null;
  return bytes === null ? period(clean(text)) : capacity(bytes);
}

export function amountName(field: Amount, { everySystem }: RecordingValues): string {
  return {
    maxSize: 'Largest size',
    keepRaw: `Every ${period(everySystem)}`,
    keepMinute: 'Every minute',
    keepQuarterHour: 'Every 15 minutes',
    keepEvents: 'Events',
    keepAlerts: 'Alerts',
    everySystem: 'CPU, memory, disks, network',
    everyProcesses: 'Processes, services, ports',
  }[field];
}

/** The limits of what can be typed, as the agent has them. */
export function limitsOf(field: Amount, values: RecordingValues): string {
  const { everySystem, keepRaw, keepMinute, keepQuarterHour } = values;
  return {
    maxSize: 'At least 10 MB',
    keepRaw: `Up to ${period(keepMinute)} (every minute)`,
    keepMinute: `From ${period(keepRaw)} (every ${period(everySystem)}) to ${period(keepQuarterHour)} (every 15 minutes)`,
    keepQuarterHour: `From ${period(keepMinute)} (every minute) to 100 years`,
    keepEvents: 'Up to 100 years',
    keepAlerts: 'Up to 100 years',
    everySystem: 'From 1 s to 10 min',
    everyProcesses: 'From 1 s to 1 h',
  }[field];
}

/** The steps, what comes with Pocketop and what is set, each amount once and the smallest first. */
export function choicesOf(field: Amount, { values, before }: Pick<Recording, 'values' | 'before'>): string[] {
  const choices = new Map<number, string>();
  for (const step of [...STEPS[field], before[field], values[field]]) {
    const amount = amountOf(field, step);
    if (amount !== null && !choices.has(amount)) choices.set(amount, step);
  }
  return [...choices].sort(([a], [b]) => a - b).map(([, step]) => step);
}

export const THING_WORDS: Record<Thing, { icon: IconName; title: string; second: string }> = {
  containers: { icon: 'container', title: 'Containers', second: 'When one starts or stops' },
  processes: { icon: 'running', title: 'Processes', second: 'Every process and what it used' },
  traffic: { icon: 'network', title: 'Network use per program', second: 'And with which address' },
  services: { icon: 'service', title: 'Services', second: 'When one starts, stops or fails' },
  ports: { icon: 'ports', title: 'Open ports', second: 'When one opens or closes' },
  temperatures: { icon: 'heat', title: 'Temperatures', second: 'Of all sensors' },
  gpus: { icon: 'graphics', title: 'Graphics cards', second: 'Use, memory, temperature and power' },
};

/** The question before something is deleted, with what is lost. */
export function deleteQuestion(
  field: Kept,
  next: string,
  values: RecordingValues,
  there: Pick<Status, 'oldest' | 'databaseBytes'> | null,
  name: string,
  now = Date.now(),
): { title: string; text: string; action: string } {
  if (field === 'maxSize') {
    return {
      title: `At most ${amountText(field, next)}?`,
      text: `${there?.databaseBytes ? `${name} keeps ${size(there.databaseBytes)} now. ` : ''}What does not fit is deleted for good, details first: every ${period(values.everySystem)} older than 6 hours, then every minute older than 2 days, then every 15 minutes older than 30 days. A long history stays, with less detail.`,
      action: 'Delete what does not fit',
    };
  }
  const cut = now - periodMs(next)!;
  const day = new Date(cut).getFullYear() === new Date(now).getFullYear() ? date(cut) : dateAndYear(cut);
  const back = there?.oldest ? `, back to ${dateAndYear(there.oldest)}` : '';
  const older = `On ${name}, only what is from ${day} on is kept. What is older is deleted for good.`;
  return {
    keepRaw: {
      title: `Keep every ${period(values.everySystem)} for ${period(next)}?`,
      text: `On ${name}, the values of every ${period(values.everySystem)} before ${day} are deleted for good. The averages of every minute stay.`,
      action: 'Delete older values',
    },
    keepMinute: {
      title: `Keep every minute for ${period(next)}?`,
      text: `On ${name}, the minutes before ${day} are deleted for good, and with them what each process used. The averages of 15 minutes stay${back}, with what each app used.`,
      action: 'Delete older minutes',
    },
    keepQuarterHour: { title: `Keep every 15 minutes for ${period(next)}?`, text: older, action: 'Delete older averages' },
    keepEvents: { title: `Keep events for ${period(next)}?`, text: older, action: 'Delete older events' },
    keepAlerts: { title: `Keep alerts for ${period(next)}?`, text: older, action: 'Delete older alerts' },
  }[field];
}

/** The table and the name of each value in the config file. */
const IN_CONFIG: Record<Exclude<Field, 'quietHours'>, [table: 'sampling' | 'collectors' | 'history', key: string]> = {
  everySystem: ['sampling', 'system'],
  everyProcesses: ['sampling', 'processes'],
  temperatures: ['collectors', 'temperatures'],
  gpus: ['collectors', 'gpus'],
  processes: ['collectors', 'processes'],
  traffic: ['collectors', 'traffic'],
  services: ['collectors', 'services'],
  ports: ['collectors', 'ports'],
  containers: ['collectors', 'containers'],
  history: ['history', 'enabled'],
  keepRaw: ['history', 'raw'],
  keepMinute: ['history', 'minute'],
  keepQuarterHour: ['history', 'quarter_hour'],
  keepEvents: ['history', 'events'],
  keepAlerts: ['history', 'alerts'],
  maxSize: ['history', 'max_size'],
};

export type ConfigField = keyof typeof IN_CONFIG;

const same = (field: ConfigField, a: RecordingValues, b: RecordingValues): boolean => {
  const [one, two] = [a[field], b[field]];
  return typeof one === 'string' ? amountOf(field as Amount, one) === amountOf(field as Amount, two as string) : one === two;
};

/**
 * The lines of the config file that turn what a machine records into `wanted`, for where no client
 * may send that. `wanted` has to pass `recordingProblem`. `held` are those that the file cannot set:
 * a client chose something else, and in the file the value that comes with Pocketop counts as not
 * set, so what the client chose stays. A choice that the file hid until then comes back the same
 * way, and is held the next time.
 */
export function configLines(recording: Recording, wanted: RecordingValues): { text: string; held: ConfigField[] } {
  const { values, before } = recording;
  const fields = Object.keys(IN_CONFIG) as ConfigField[];
  const changes = fields.filter((field) => !same(field, wanted, values));
  const held = changes.filter((field) => !isInFile(recording, field) && same(field, wanted, before));
  const lines = new Set(changes.filter((field) => !held.includes(field)));

  // The agent also checks the file on its own: what has less detail is kept at least as long there
  // too. Where it would not be, the other levels are written as well.
  const levels = ['keepRaw', 'keepMinute', 'keepQuarterHour'] as const;
  const [raw, minute, quarter] = levels.map((field) => periodMs((lines.has(field) ? wanted : before)[field])!);
  if (minute! < raw! || quarter! < minute!) {
    for (const field of levels) if (!same(field, wanted, before)) lines.add(field);
  }

  const tables = new Map<string, string[]>();
  for (const field of fields.filter((one) => lines.has(one))) {
    const [table, key] = IN_CONFIG[field];
    const value = wanted[field];
    tables.set(table, [...(tables.get(table) ?? []), `${key} = ${typeof value === 'string' ? `"${value}"` : value}`]);
  }
  const text = [...tables].map(([table, set]) => [`[${table}]`, ...set].join('\n')).join('\n\n');
  return { text, held };
}

/** Where the config file of a machine is, how to open and check it, and where the agent keeps what clients changed. */
export function configFile(system: string): { path: string; edit: string; check: string; changes: string } {
  if (/^windows/i.test(system)) {
    const folder = 'C:\\ProgramData\\pocketop';
    return {
      path: `${folder}\\config.toml`,
      edit: `notepad ${folder}\\config.toml`,
      check: 'pocketop config check',
      changes: `${folder}\\state\\recording-edits.json`,
    };
  }
  const isMac = /^macos/i.test(system);
  const path = isMac ? '/usr/local/etc/pocketop/config.toml' : '/etc/pocketop/config.toml';
  return {
    path,
    edit: isMac ? `sudo nano ${path}` : `sudoedit ${path}`,
    check: 'sudo pocketop config check',
    changes: `${isMac ? '/usr/local/var/pocketop' : '/var/lib/pocketop'}/recording-edits.json`,
  };
}
