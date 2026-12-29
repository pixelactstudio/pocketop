// The pictures of what is new, one file for each. They belong to the newest entry of lib/news.ts and
// go with it: the first change after a release deletes the old ones. Nothing else in the app uses them.
import { Crashes } from './crashes.tsx';
import { Order } from './order.tsx';
import { Updates } from './updates.tsx';

/** Named like their files. `label` is for TalkBack. */
export const PICTURES = {
  order: { Picture: Order, label: 'A picture of the list of machines, where a finger drags nova above atlas' },
  crashes: { Picture: Crashes, label: 'A picture of the events of a machine, where only the crashes are shown' },
  updates: { Picture: Updates, label: 'A picture of an update that downloads and is then ready to install' },
};
