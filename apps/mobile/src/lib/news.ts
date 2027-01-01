// What is new in this app, in the words of the app. It comes with the build, so nothing is asked for.
// Whoever adds something that a user should know of adds it here, as AGENTS.md says.
import type { IconName } from '../ui/icons.ts';
import type { PICTURES } from '../ui/news/index.ts';

type Item = {
  icon: IconName;
  title: string;
  second: string;
  /** Only in the newest entry, for up to three of its items. */
  picture?: keyof typeof PICTURES;
};

export type News = {
  /** Which part of the list was seen is kept as this, so it only grows: `2026-12-28`. */
  day: string;
  /** The version that was out then. All that is new until the next release goes into one entry. */
  after: string;
  items: readonly Item[];
};

export const NEWS: readonly News[] = [
  {
    day: '2027-01-01',
    after: '0.3.0',
    items: [
      { icon: 'heat', title: 'See when your fans were loud', second: 'A graph for each fan, below the temperatures', picture: 'fans' },
      { icon: 'laptop', title: 'Temperatures on Windows', second: 'Around the processor, and of NVMe drives' },
      { icon: 'disk', title: 'Sensors with plain names', second: 'SSD, Wi-Fi or mainboard instead of a model number' },
      { icon: 'machine', title: 'Fans and processor power on Windows', second: 'With the free program LibreHardwareMonitor' },
      { icon: 'warning', title: 'Programs that crashed on Windows', second: 'Which one it was, when, and why' },
      { icon: 'network', title: 'Know when Tailscale is off', second: 'Tap the line above your machines to turn it on' },
      { icon: 'updates', title: 'Hear of each update sooner', second: 'The app looks for one each time you open it' },
      { icon: 'program', title: 'See much more of a Mac', second: 'Services, ports, logs, and the network of each program' },
    ],
  },
  {
    day: '2026-12-31',
    after: '0.2.0',
    items: [
      { icon: 'share', title: 'One link adds all your machines', second: 'To show them on another phone or a computer' },
      { icon: 'disk', title: 'Know when a disk is failing', second: 'With an alert, and with how worn each SSD is' },
      { icon: 'heat', title: 'Temperature beside the processor', second: 'Amber when it comes within 10 degrees of its limit' },
      { icon: 'program', title: 'See what crashed, and when', second: 'In the events of each machine that runs Linux' },
      { icon: 'laptop', title: 'Remove a lost phone from all machines', second: 'Under Devices in the settings' },
      { icon: 'offline', title: 'Paired at home, found when away', second: 'Over Tailscale, and after a new address' },
      { icon: 'machine', title: 'Put your machines in your own order', second: 'Hold one in the list and drag it' },
      { icon: 'updates', title: 'Updates say how they go', second: 'How far they are, and what came of them' },
      { icon: 'device', title: 'Foldable phones and tablets', second: 'Two pages, one on each side of the fold' },
      { icon: 'keep', title: 'Pin a graphics card', second: 'The overview then always shows that one' },
      { icon: 'network', title: 'A page for each network interface', second: 'With its own graph, history and addresses' },
      { icon: 'battery', title: 'See how worn a battery is', second: 'How much of its original capacity it still holds' },
    ],
  },
  {
    day: '2026-12-28',
    after: '0.1.0',
    items: [
      { icon: 'bell', title: 'Alert me about this', second: 'For a disk, a program or a service' },
      { icon: 'offline', title: 'Help when a machine is offline', second: 'What was tried, and what to check' },
      { icon: 'lock', title: 'Hold a live graph', second: 'It stops, and you can read a value' },
      { icon: 'machine', title: 'Hold a machine in the list', second: 'To rename, connect again or remove it' },
      { icon: 'device', title: 'Keep the screen on', second: 'While you watch live values, in the settings' },
      { icon: 'search', title: 'Some things are not listed here', second: 'Try holding, pulling and tapping' },
    ],
  },
];

type WithPicture = Item & Required<Pick<Item, 'picture'>>;

/** What is shown with a picture. */
export const slidesOf = ({ items }: News): WithPicture[] => items.filter((item): item is WithPicture => item.picture !== undefined);

/** Where the news open after an update. */
export const newsPage = (news = NEWS): '/news' | '/settings/news' =>
  news[0] && slidesOf(news[0]).length > 0 ? '/news' : '/settings/news';

/** The last day that was seen. Null for an app that has never kept one. */
export const checkSeen = (value: unknown): string | null =>
  typeof value === 'string' && /^\d{4}-\d\d-\d\d$/.test(value) ? value : null;

/**
 * Whether to show the news by itself: once after an update. Somebody who has just installed the app
 * has no machine yet, and nothing is new to them.
 */
export function hasNews(seen: string | null, hasMachines: boolean, news = NEWS): boolean {
  const newest = news[0]?.day;
  return hasMachines && newest !== undefined && (seen === null || seen < newest);
}

/** The start of that day on this phone. */
export function timeOf(day: string): number {
  const [year, month, date] = day.split('-').map(Number);
  return new Date(year!, month! - 1, date).getTime();
}
