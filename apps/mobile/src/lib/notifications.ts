// What all machines told, which of it was seen, and what this phone still has to tell. Only this
// phone knows about it: rules fire and receivers get their messages all the same.
import type { Alert, Event, EventKind, Severity } from '@pocketop/protocol';

import { isAlert } from './check.ts';
import { pastAlerts, thingOf } from './events.ts';
import { unitName } from './said.ts';
import type { Tell } from './settings.ts';

const DAY = 86_400_000;
/** How long an alert that has ended stays in the list. */
const KEEP = 7 * DAY;
/** A service that fails all the time must not fill the phone. */
const MOST_ENDED = 500;

/** An alert of a machine, while it fires and for a while afterwards. */
export type Note = Alert & {
  /** The fingerprint of the machine. */
  machine: string;
  /** When it was over, or null while it fires. */
  ended: number | null;
  seen: boolean;
  /** Stands in the row of the machine while it fires. */
  inFront: boolean;
  /**
   * As how severe it was when this phone last decided whether to tell it. That happens once, so a
   * change of the settings does not bring up old alerts.
   */
  decided: Severity | null;
  /** The phone did tell it, and not its end yet. */
  told: boolean;
};

export type Ignored = Alert & {
  machine: string;
  /** Until this moment, until it ends or gets worse, or always. */
  until: number | 'change' | 'always';
};

export type Notifications = {
  notes: Note[];
  ignored: Ignored[];
  /** When each machine last said what fires, on its own clock. That can differ from this phone's. */
  read: Record<string, number>;
};

export const EMPTY_NOTIFICATIONS: Notifications = { notes: [], ignored: [], read: {} };

/** What a machine says now. */
export type Report = {
  machine: string;
  /** Now, on the clock of the machine, as all times of its alerts and events. */
  time: number;
  /** All that fire. */
  alerts: Alert[];
  /** From `eventsFrom` on, or none while the app is open and only the alerts arrive. */
  events: Event[];
};

/** What to show as a message of Android. One with the same `id` takes the place of the other. */
export type Message = { id: string; kind: 'firing' | 'ended'; note: Note };

type Key = Pick<Note, 'machine' | 'rule' | 'subject'>;

export const idOf = ({ machine, rule, subject }: Key): string => JSON.stringify([machine, rule, subject]);

const isOne = (a: Key, b: Key) =>
  a.machine === b.machine && a.rule === b.rule && a.subject === b.subject;

/** Also another run of the same service, which systemd gives a name of its own. */
const isAlike = (a: Key, b: Key) =>
  a.machine === b.machine && a.rule === b.rule && unitName(a.subject) === unitName(b.subject);

const RANK: Record<string, number> = { info: 0, warning: 1, critical: 2 };
const isWorse = (now: Severity, before: Severity | null) =>
  (RANK[now] ?? 0) > (before === null ? -1 : (RANK[before] ?? 0));

/** The kinds that a report needs. */
export const ALERT_EVENTS: EventKind[] = ['alertFiring', 'alertResolved'];

/**
 * From when on to ask for events. `now` is that of the machine. Earlier than the last time, because
 * somebody can have set its clock back. Events that are known already change nothing.
 */
export function eventsFrom(state: Notifications, machine: string, now: number): number {
  return Math.max(now - KEEP, Math.min(now, state.read[machine] ?? 0) - 15 * 60_000);
}

/**
 * Takes in what a machine says now, and says what the phone has to tell. The new state has to be
 * saved before anything is told. Then nothing is told twice, whatever happens in between.
 */
export function follow(
  state: Notifications,
  report: Report,
  tell: Tell,
  now: number,
): { state: Notifications; tell: Message[] } {
  const { machine, time, alerts } = report;
  const isFirst = state.read[machine] === undefined;
  const notes = state.notes.filter((note) => note.machine === machine).map((note) => ({ ...note }));
  let ignored = state.ignored;
  const messages: Message[] = [];
  const decide = (note: Note) => {
    if (!isWorse(note.severity, note.decided)) return;
    note.decided = note.severity;
    // One that got worse is told again.
    if (note.ended !== null) return;
    if (isIgnored(ignored, note, now) || !tells(tell, note)) return;
    note.told = true;
    messages.push({ id: idOf(note), kind: 'firing', note });
  };

  for (const note of notes) {
    if (note.ended !== null) continue;
    const alert = alerts.find((alert) => alert.rule === note.rule && alert.subject === note.subject);
    if (alert?.since === note.since) {
      if (isWorse(alert.severity, note.severity)) note.seen = false;
      note.severity = alert.severity;
      note.message = alert.message;
      continue;
    }
    note.ended = endOf(note, report.events) ?? Math.max(note.since, alert?.since ?? time);
    note.inFront = false;
    if (note.told && tell.on && tell.ended && !isIgnored(ignored, note, now)) {
      messages.push({ id: idOf(note), kind: 'ended', note });
      note.told = false;
    }
  }
  const past = pastAlerts(report.events, alerts);
  for (const alert of past.filter(({ to }) => to !== null).reverse()) {
    const known = notes.some(
      (note) =>
        note.rule === alert.rule &&
        isSameThing(note, alert) &&
        note.since <= alert.from &&
        (note.ended === null || note.ended >= alert.from),
    );
    // It began and ended while nobody looked, so there is nothing left to tell.
    if (!known) {
      const { rule, subject, severity, message, from, to } = alert;
      const note = { machine, rule, subject, severity, message, since: from, ended: to };
      notes.push({ ...note, seen: isFirst, inFront: false, decided: severity, told: false });
    }
  }

  for (const alert of alerts) {
    const { rule, subject, severity, message, since } = alert;
    const known = notes.find(
      (note) => note.rule === rule && note.subject === subject && note.since === since,
    );
    if (known) {
      // An answer from before can say that it was over.
      known.ended = null;
      continue;
    }
    const note = { machine, rule, subject, severity, message, since, ended: null };
    notes.push({ ...note, seen: false, inFront: false, decided: null, told: false });
  }

  ignored = ignored.filter((one) => {
    if (typeof one.until === 'number') return one.until > now;
    if (one.until === 'always' || one.machine !== machine) return true;
    const note = notes.find((note) => isOne(note, one) && note.since === one.since);
    return note !== undefined && note.ended === null && !isWorse(note.severity, one.severity);
  });
  for (const note of notes) decide(note);

  const others = state.notes.filter((note) => note.machine !== machine);
  return {
    state: { notes: tidy([...others, ...notes], now), ignored, read: { ...state.read, [machine]: time } },
    tell: messages,
  };
}

/** An older agent names the thing only in the message. */
const isSameThing = (note: Note, { subject, message }: { subject: string; message: string }) =>
  note.subject === subject || (subject === thingOf(message) && thingOf(note.message) === subject);

function endOf(note: Note, events: Event[]): number | null {
  const ends = events.filter(
    ({ kind, subject, about, message, time }) =>
      kind === 'alertResolved' &&
      subject === note.rule &&
      time >= note.since &&
      (about === null ? thingOf(message) === thingOf(note.message) : about === note.subject),
  );
  return ends.length > 0 ? Math.min(...ends.map(({ time }) => time)) : null;
}

function tells(tell: Tell, { rule, severity }: Note): boolean {
  if (!tell.on) return false;
  if (tell.services && rule === 'service failed') return true;
  return (tell.critical && severity === 'critical') || (tell.warnings && severity === 'warning');
}

function tidy(notes: Note[], now: number): Note[] {
  const ended = notes
    .filter((note) => note.ended !== null && note.ended > now - KEEP)
    .sort((a, b) => b.ended! - a.ended!)
    .slice(0, MOST_ENDED);
  return [...notes.filter((note) => note.ended === null), ...ended];
}

export function isIgnored(ignored: Ignored[], note: Note, now: number): boolean {
  return ignored.some((one) => {
    if (!isAlike(one, note)) return false;
    if (one.until === 'always') return true;
    // Those before it stand in the same row, so they go with it.
    if (one.until === 'change') return note.since <= one.since && !isWorse(note.severity, one.severity);
    return now < one.until;
  });
}

const shown = ({ notes, ignored }: Notifications, now: number): Note[] =>
  notes.filter((note) => !isIgnored(ignored, note, now));

/** For the page Notifications. The latest first, by the time it began, or ended when it is over. */
export function lists(state: Notifications, now: number): { fresh: Note[]; earlier: Note[] } {
  const moment = (note: Note) => note.ended ?? note.since;
  const all = shown(state, now)
    .filter((note) => note.ended === null || note.ended > now - KEEP)
    .sort((a, b) => moment(b) - moment(a));
  return { fresh: all.filter(({ seen }) => !seen), earlier: all.filter(({ seen }) => seen) };
}

export type Filter = 'all' | 'critical' | 'warning' | 'ended';

/** For the chips with more than ten machines. What has ended is neither critical nor a warning. */
export function matches(note: Note, filter: Filter): boolean {
  if (filter === 'all') return true;
  return filter === 'ended' ? note.ended !== null : note.ended === null && note.severity === filter;
}

/** The blue dot of the bell. */
export function hasNew(state: Notifications, now: number): boolean {
  return shown(state, now).some(({ seen }) => !seen);
}

/** When the page Notifications closes. `shown` is what stood there when somebody could last see it. */
export function see(state: Notifications, shown: Notifications = state): Notifications {
  const stood = (note: Note) =>
    shown.notes.some(
      (one) =>
        isOne(one, note) && one.since === note.since && one.ended === note.ended && one.severity === note.severity,
    );
  return { ...state, notes: state.notes.map((note) => (note.seen || !stood(note) ? note : { ...note, seen: true })) };
}

/** The dot of a machine. Full while the worst alert was not seen. An info has none. */
export type Mark = { severity: 'critical' | 'warning'; isNew: boolean };

export function markOf(state: Notifications, machine: string, now: number): Mark | null {
  const firing = firingOn(state, machine, now);
  for (const severity of ['critical', 'warning'] as const) {
    const all = firing.filter((note) => note.severity === severity);
    if (all.length > 0) return { severity, isNew: all.some(({ seen }) => !seen) };
  }
  return null;
}

/** What fires on a machine and is not ignored: the worst first, then the latest. */
export function firingOn(state: Notifications, machine: string, now: number): Note[] {
  return shown(state, now)
    .filter((note) => note.machine === machine && note.ended === null)
    .sort((a, b) => RANK[b.severity]! - RANK[a.severity]! || b.since - a.since);
}

/** What stands in the row of a machine because of "Keep in front". */
export function inFrontOf(state: Notifications, machine: string, now: number): Note[] {
  return firingOn(state, machine, now).filter(({ inFront }) => inFront);
}

export function setInFront(state: Notifications, note: Note, inFront: boolean): Notifications {
  const change = (one: Note) =>
    isOne(one, note) && one.since === note.since && one.ended === null ? { ...one, inFront } : one;
  return { ...state, notes: state.notes.map(change) };
}

/** `day` is 24 hours from now. What has ended can only be ignored always. */
export function ignore(
  state: Notifications,
  note: Note,
  how: 'change' | 'day' | 'always',
  now: number,
): Notifications {
  const { machine, rule, subject, severity, message, since } = note;
  const until = how === 'day' ? now + DAY : note.ended === null ? how : 'always';
  const one = { machine, rule, subject, severity, message, since, until };
  return { ...state, ignored: [one, ...state.ignored.filter((other) => !isAlike(other, note))] };
}

/** For "Bring back", and to undo `ignore`. */
export function bringBack(state: Notifications, note: Key): Notifications {
  return { ...state, ignored: state.ignored.filter((one) => !isAlike(one, note)) };
}

/** For the page Ignored and its number. */
export function ignoredNow({ ignored }: Notifications, now: number): Ignored[] {
  return ignored.filter(({ until }) => typeof until !== 'number' || until > now);
}

/** When a machine is removed. */
export function forget(state: Notifications, machine: string): Notifications {
  const { notes, ignored } = state;
  const { [machine]: _, ...others } = state.read;
  return {
    notes: notes.filter((note) => note.machine !== machine),
    ignored: ignored.filter((one) => one.machine !== machine),
    read: others,
  };
}

/** For what was saved. Leaves out what does not have the expected form. */
export function checkNotifications(value: unknown): Notifications {
  const { notes, ignored, read } = (value ?? {}) as Partial<Record<keyof Notifications, unknown>>;
  const items = (list: unknown) => (Array.isArray(list) ? list : []);
  const isTime = (time: unknown) => typeof time === 'number' && Number.isFinite(time);
  const isKept = (one: Ignored | Note) => isAlert(one) && typeof one.machine === 'string';
  return {
    notes: items(notes)
      .filter((note: Note) => isKept(note) && (note.ended === null || isTime(note.ended)))
      .map((note: Note) => ({
        ...note,
        seen: note.seen === true,
        inFront: note.inFront === true,
        // When in doubt, it was told already.
        decided: note.decided ?? note.severity,
        told: note.told === true,
      })),
    ignored: items(ignored).filter(
      (one: Ignored) => isKept(one) && (one.until === 'change' || one.until === 'always' || isTime(one.until)),
    ),
    read: Object.fromEntries(
      Object.entries(typeof read === 'object' && read !== null ? read : {}).filter(([, time]) => isTime(time)),
    ),
  };
}
