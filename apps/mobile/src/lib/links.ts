// The links that messages and widgets open. Everything in them is encoded, so that no name of a
// machine, disk or service can lead to another page.
import type { Note } from './notifications.ts';

export const LIST_LINK = 'pocketop:///';

export const machineLink = (id: string): string => `pocketop:///machine/${encodeURIComponent(id)}`;

export function alertLink({ machine, rule, subject, since }: Pick<Note, 'machine' | 'rule' | 'subject' | 'since'>): string {
  const parts = { rule, subject, since: String(since) };
  const query = Object.entries(parts).map(([name, value]) => `${name}=${encodeURIComponent(value)}`);
  return `${machineLink(machine)}/alert?${query.join('&')}`;
}

/**
 * The page of one disk, program, service or container. A name from a machine can be of any length,
 * and half a letter in it cannot be encoded.
 */
export function thingLink(id: string, page: 'disk' | 'app' | 'service' | 'container', name: string): string {
  const safe = name.slice(0, 500).replace(/[\ud800-\udfff]/gu, '\ufffd');
  return `${machineLink(id)}/${page}?${page === 'disk' ? 'mount' : 'name'}=${encodeURIComponent(safe)}`;
}

/** The latest moment that a date can be. */
const LAST_TIME = 8.64e15;

/** The number of a process has 32 bits. The agent hangs up when it gets a larger one. */
export const LAST_PROCESS = 0xffff_ffff;

/** A time, or a number of a process, as it stands in a link. Null for anything but a whole number. */
export function numberOf(text: string | undefined, most = LAST_TIME): number | null {
  return /^[1-9]\d{0,15}$/.test(text ?? '') && Number(text) <= most ? Number(text) : null;
}

/**
 * The page of such a link, or null when it is another one. The router would take the encoding away
 * and then stumble over an `&` in a name, but leaves alone what is a path already.
 */
export function pageOf(link: string): string | null {
  return /^pocketop:\/\/(\/(?:machine\/.*|widget\?.*|settings\/update)?)$/i.exec(link)?.[1] ?? null;
}
