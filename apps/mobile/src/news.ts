import { checkSeen, hasNews, NEWS } from './lib/news.ts';
import { Kept } from './lib/storage.ts';
import { getMachines } from './machines.ts';
import { storage } from './storage.ts';

const seen = new Kept(storage, 'news', checkSeen);

/** True once after an update that has something to say. */
export function takeNews(): boolean {
  const shows = hasNews(seen.get(), getMachines().length > 0);
  // Also for somebody new, so that pairing a machine later does not bring up what was always there.
  seen.set(NEWS[0]?.day ?? null);
  return shows;
}
