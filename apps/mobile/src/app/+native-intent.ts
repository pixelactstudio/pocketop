import { parsePairingLinks } from '@pocketop/client/link.ts';

import { pageOf } from '@/lib/links';
import { paired } from '@/machines';
import { openLater, openPage } from '@/open';

/** The last pairing link. Android gives it again when it starts the screen anew, such as for another display size. */
let asked = '';

const isDone = (path: string): boolean => {
  const links = parsePairingLinks(path);
  return typeof links === 'object' && links.every((link) => paired(link) !== undefined);
};

/**
 * Hands a pairing link over as it is, so that the one parser for links decides about it. The links
 * of messages and widgets open their page themselves while the app runs, above the list. While it is
 * locked, all of them wait.
 */
export function redirectSystemPath({ path, initial }: { path: string; initial: boolean }): string {
  if (/^pocketop:\/\/pair\b/i.test(path)) {
    if (initial && path === asked && isDone(path)) return '/';
    asked = path;
    const pairing = `/pair?link=${encodeURIComponent(path)}`;
    return !initial && openLater(pairing) ? '' : pairing;
  }
  const page = pageOf(path);
  if (page === null) return path;
  if (initial) return page;
  openPage(page);
  return '';
}
