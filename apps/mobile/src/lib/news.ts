// What is new in this app, in the words of the app. It comes with the build, so nothing is asked for.
// Whoever adds something that a user should know of adds it here, at the top.
import type { IconName } from '../ui/icons.ts';

export type News = {
  /** Which part of the list was seen is kept as this, so it only grows: `2026-12-28`. */
  day: string;
  items: readonly { icon: IconName; title: string; second: string }[];
};

export const NEWS: readonly News[] = [
  {
    day: '2026-12-30',
    items: [
      { icon: 'keep', title: 'Pin a graphics card', second: 'The overview then always shows that one' },
      { icon: 'network', title: 'A page for each network interface', second: 'With its own graph, history and addresses' },
    ],
  },
  {
    day: '2026-12-28',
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
