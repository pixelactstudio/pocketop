import { pageOf } from '@/lib/links';
import { openLater, openPage } from '@/open';

/**
 * Hands a pairing link over as it is, so that the one parser for links decides about it. The links
 * of messages and widgets open their page themselves while the app runs, above the list. While it is
 * locked, all of them wait.
 */
export function redirectSystemPath({ path, initial }: { path: string; initial: boolean }): string {
  if (/^pocketop:\/\/pair\b/i.test(path)) {
    const pairing = `/pair?link=${encodeURIComponent(path)}`;
    return !initial && openLater(pairing) ? '' : pairing;
  }
  const page = pageOf(path);
  if (page === null) return path;
  if (initial) return page;
  openPage(page);
  return '';
}
