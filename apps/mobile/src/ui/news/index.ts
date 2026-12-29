// The pictures of what is new, one file for each. They belong to the newest entry of lib/news.ts and
// go with it: the first change after a release deletes the old ones. Nothing else in the app uses them.
import { Crashes } from './crashes.tsx';
import { Health } from './health.tsx';
import { Order } from './order.tsx';

/** Named like their files. `label` is for TalkBack. */
export const PICTURES = {
  health: { Picture: Health, label: 'A picture of the health of a disk, whose drive says that it is failing' },
  order: { Picture: Order, label: 'A picture of the list of machines, where a finger drags nova above atlas' },
  crashes: { Picture: Crashes, label: 'A picture of the events of a machine, where only the crashes are shown' },
};
