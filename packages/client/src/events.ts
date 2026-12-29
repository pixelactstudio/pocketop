// What the events of a machine say together: alerts from start to end, gaps in the records, and how
// long a service or container ran.
import type { Alert, Event, EventKind, Point, Severity, TimeRange } from '@pocketop/protocol';

/** `Disk /home` of `Disk /home: 93% used`. It is the same when an alert begins and ends. */
export const thingOf = (message: string): string => message.split(': ')[0]!;

export type PastAlert = {
  rule: string;
  /** Which disk, service and so on. An older agent only says it in the message. */
  subject: string;
  severity: Severity;
  message: string;
  from: number;
  /** Null while it fires. */
  to: number | null;
};

/**
 * Alerts from their beginning to their end, the latest first. `alerts` are those that fire now: they
 * know since when, and an alert that is not among them is over. Without them, the last one of each
 * thing may still fire.
 */
export function pastAlerts(events: Event[], alerts: Alert[] | null = null): PastAlert[] {
  const open = new Map<string, PastAlert>();
  const past: PastAlert[] = [];
  for (const event of [...events].sort((a, b) => a.time - b.time)) {
    const { kind, subject: rule, about, message, severity, time } = event;
    if (kind !== 'alertFiring' && kind !== 'alertResolved') continue;
    const subject = about ?? thingOf(message);
    const key = `${rule}\n${subject}`;
    const before = open.get(key);
    if (before) before.to = time;
    open.delete(key);
    if (kind === 'alertFiring') {
      const alert = { rule, subject, severity, message, from: time, to: null };
      open.set(key, alert);
      past.push(alert);
    }
  }
  for (const { rule, subject, severity, message, since } of alerts ?? []) {
    const known = open.get(`${rule}\n${subject}`) ?? open.get(`${rule}\n${thingOf(message)}`);
    if (known) {
      open.delete(`${rule}\n${known.subject}`);
      Object.assign(known, { subject, message, severity, from: Math.min(known.from, since) });
    } else past.push({ rule, subject, severity, message, from: since, to: null });
  }
  // The rule was changed or removed while these fired.
  const ended = alerts ? new Set(open.values()) : new Set();
  return past.filter((alert) => !ended.has(alert)).sort((a, b) => b.from - a.from);
}

export type Gap = TimeRange & {
  /** Asleep, switched off or restarted, or only without the agent. */
  why: 'asleep' | 'off' | 'agent';
};

const NOTHING = /^Nothing was recorded for (?:(\d+) d )?(?:(\d+) h ?)?(?:(\d+) min)?: (.*)$/;

/**
 * Times without records, from the events of the kind `agent`. The agent only says how many minutes
 * or hours they had: with the points of a curve, a gap begins where the curve ends.
 */
export function gaps(events: Event[], points: Point[] = []): Gap[] {
  return events
    .flatMap(({ kind, message, time }) => {
      const [, days = 0, hours = 0, minutes = 0, reason] = (kind === 'agent' && NOTHING.exec(message)) || [];
      if (reason === undefined) return [];
      const length = Number(days) * 86_400_000 + Number(hours) * 3_600_000 + Number(minutes) * 60_000;
      const why = reason.includes('asleep') ? 'asleep' : reason.includes('off') ? 'off' : 'agent';
      let from = time - length;
      // After more than a day the agent leaves out the minutes, so it can have begun an hour earlier.
      const earliest = from - (Number(days) > 0 ? 3_600_000 : 60_000);
      for (const point of points) {
        if (point.time >= earliest && point.time < time - 60_000) from = Math.max(earliest, point.time);
      }
      return [{ from, to: time, why } as const];
    })
    .sort((a, b) => a.from - b.from);
}

/** The gap that a moment lies in, so that its values are dashes. */
export function gapAt(all: Gap[], time: number): Gap | null {
  return all.find(({ from, to }) => time > from && time < to) ?? null;
}

export type RunState = 'running' | 'stopped' | 'failed';

export type Ran = {
  /** Percent of the time that was recorded. Null when nothing was. */
  percent: number | null;
  /** One after the other, for the bar. Gaps in the records are left out. */
  parts: (TimeRange & { state: RunState })[];
  stopped: { times: number; ms: number };
  failed: { times: number; ms: number };
};

/** The state before and after each change that the agent records. */
const CHANGES: [text: string, before: RunState, after: RunState][] = [
  ['ended and was restarted', 'running', 'running'],
  ['was restarted', 'running', 'running'],
  ['started', 'stopped', 'running'],
  ['stopped', 'running', 'stopped'],
  ['failed', 'running', 'failed'],
];

/**
 * How long a service or container ran within a range, from its events. `now` is its state at the end
 * of the range, and corrects what happened while nothing was recorded.
 */
export function ran(events: Event[], name: string, range: TimeRange, now: RunState, breaks: Gap[] = []): Ran {
  const changes = events
    .filter(({ kind, subject }) => (kind === 'service' || kind === 'container') && subject === name)
    .sort((a, b) => a.time - b.time)
    .flatMap(({ time, message }) => {
      const found = CHANGES.find(([text]) => message.startsWith(`${name} ${text}`));
      return found ? [{ time, before: found[1], after: found[2] }] : [];
    });
  const inside = changes.filter(({ time }) => time > range.from && time <= range.to);
  const last = changes.findLast(({ time }) => time <= range.from);

  let state = last?.after ?? inside[0]?.before ?? now;
  let from = range.from;
  const parts: Ran['parts'] = [];
  const until = (to: number) => {
    const before = parts.at(-1);
    if (to <= from) return;
    if (before?.state === state && before.to === from) before.to = to;
    else parts.push({ from, to, state });
  };
  const steps = [
    ...inside.map((change) => ({ ...change, end: change.time })),
    ...breaks.map((gap) => ({ time: gap.from, end: gap.to, before: null, after: null })),
  ].sort((a, b) => a.time - b.time);
  const isLast = (time: number) => !inside.some((change) => change.time > time);
  for (const { time, end, after } of steps) {
    until(Math.min(time, range.to));
    from = Math.max(from, Math.min(end, range.to));
    if (after) state = after;
    // What changed in a gap is not recorded, but afterwards it is what it is now, or what the next
    // change says it was.
    else state = isLast(time) ? now : (inside.find((change) => change.time > time)?.before ?? state);
  }
  until(range.to);

  const total = (wanted: RunState) =>
    parts.reduce((ms, part) => (part.state === wanted ? ms + part.to - part.from : ms), 0);
  const of = (wanted: RunState) => ({
    // A gap in between does not make it happen again.
    times: parts.filter((part, i) => part.state === wanted && parts[i - 1]?.state !== wanted).length,
    ms: total(wanted),
  });
  const [stopped, failed, running] = [of('stopped'), of('failed'), total('running')];
  const all = running + stopped.ms + failed.ms;
  return { percent: all > 0 ? (running / all) * 100 : null, parts, stopped, failed };
}

/** The choices of a list of events. */
export const EVENT_FILTERS = ['All', 'Warnings', 'Alerts', 'Services', 'Containers', 'Ports', 'Crashes', 'Phones', 'Pocketop'] as const;
export type EventFilter = (typeof EVENT_FILTERS)[number];

const FILTERED: Partial<Record<EventFilter, EventKind[]>> = {
  Alerts: ['alertFiring', 'alertResolved'],
  Services: ['service'],
  Containers: ['container'],
  Ports: ['port'],
  Crashes: ['crash', 'outOfMemory'],
  Phones: ['device', 'action'],
  Pocketop: ['agent'],
};

export const isOfFilter = (filter: EventFilter, { kind, severity }: Event): boolean =>
  filter === 'All' || (filter === 'Warnings' ? severity !== 'info' : FILTERED[filter]!.includes(kind));
