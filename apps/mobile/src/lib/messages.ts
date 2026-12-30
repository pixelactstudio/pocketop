// What stands in the messages of this phone, and which of them may still be there.
import { cleanText } from '@pocketop/client/check.ts';
import { since, span } from '@pocketop/client/format.ts';
import { saidOf } from '@pocketop/client/said.ts';

import { alertLink } from './links.ts';
import type { Tell } from './settings.ts';
import { idOf, ignore, isIgnored, type Message, type Note, type Notifications } from './notifications.ts';

export type Channel = 'critical' | 'warning' | 'ended';

/** What this phone tells by itself, with the settings of this app and those of Android. */
export function tellsNow(
  tell: Tell,
  { allowed, blocked }: { allowed: boolean; blocked: Channel[] },
): 'critical alerts' | 'others' | null {
  const can = (channel: Channel) => tell.on && allowed && !blocked.includes(channel);
  if (tell.critical && can('critical')) return 'critical alerts';
  const others = (tell.warnings && can('warning')) || (tell.services && (can('critical') || can('warning')));
  return others ? 'others' : null;
}

/** A message as Android shows it. One with the same `id` takes the place of the other. */
export type AndroidMessage = {
  id: string;
  kind: Message['kind'];
  channel: Channel;
  title: string;
  text: string;
  /** Android writes how long ago that was. */
  time: number;
  link: string;
};

export function androidMessage({ id, kind, note }: Message, machine: string, now: number): AndroidMessage {
  const isOver = kind === 'ended' && note.ended !== null;
  const state = isOver ? `ended after ${span(note.ended! - note.since)}` : since(note.since, now);
  return {
    id,
    kind,
    channel: kind === 'ended' ? 'ended' : note.severity === 'critical' ? 'critical' : 'warning',
    title: saidOf(cleanText(note.message, 200)).line,
    text: `${cleanText(machine, 100)}, ${state}`,
    time: isOver ? note.ended! : note.since,
    link: alertLink(note),
  };
}

export const messageKey = ({ id, kind }: Pick<Message, 'id' | 'kind'>): string => `${kind} ${id}`;

/**
 * All others go away: their alert has ended, is ignored or was seen in the app. A message that one
 * has ended stays also when the alert was seen before. It goes when the page Notifications closes.
 */
export function messagesToKeep(state: Notifications, now: number): string[] {
  const firing = new Set(state.notes.filter(({ ended }) => ended === null).map(idOf));
  return state.notes
    .filter((note) => (note.ended !== null || !note.seen) && !isIgnored(state.ignored, note, now))
    // That it ended says nothing any more when it fires again.
    .filter((note) => note.ended === null || !firing.has(idOf(note)))
    .map((note) => messageKey({ id: idOf(note), kind: note.ended === null ? 'firing' : 'ended' }));
}

/** When the page Notifications closes: only the messages about what nobody has seen there stay. */
export function messagesUnseen(state: Notifications, now: number): string[] {
  return messagesToKeep({ ...state, notes: state.notes.filter(({ seen }) => !seen) }, now);
}

/** "Ignore for a day" on a message, which works without the app. */
export type Tap = { id: string; time: number };

export function ignoreTapped(state: Notifications, taps: Tap[]): Notifications {
  return taps.reduce((state, { id, time }) => {
    const [latest] = state.notes.filter((note) => idOf(note) === id).sort((a: Note, b: Note) => b.since - a.since);
    return latest ? ignore(state, latest, 'day', time) : state;
  }, state);
}
