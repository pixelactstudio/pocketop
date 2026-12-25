// The list of machines: in which order, and which of them.
import type { Status } from './connection.ts';
import type { Mark } from './notifications.ts';

export type Listed = { name: string; tags: string[]; status: Status; mark: Mark | null };

/** Critical, warning, then by name, and offline last. While the first ones connect, only by name. */
export function inOrder<T extends Listed>(machines: T[]): T[] {
  const byName = (a: T, b: T) => a.name.localeCompare(b.name);
  if (machines.some(({ status }) => status === 'connecting')) return [...machines].sort(byName);
  const rank = ({ status, mark }: T) => {
    if (status === 'offline' || status === 'refused') return 3;
    return mark === null ? 2 : mark.severity === 'critical' ? 0 : 1;
  };
  return [...machines].sort((a, b) => rank(a) - rank(b) || byName(a, b));
}

/** By name or tag. Everything while nothing is typed. */
export function matching<T extends Listed>(machines: T[], search: string): T[] {
  const wanted = search.trim().toLowerCase();
  return machines.filter(({ name, tags }) => [name, ...tags].some((text) => text.toLowerCase().includes(wanted)));
}

/** For the chips: every tag with the number of its machines. */
export function tagsOf(machines: Listed[]): { tag: string; machines: number }[] {
  const counts = new Map<string, number>();
  for (const { tags } of machines) for (const tag of tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  return [...counts]
    .map(([tag, machines]) => ({ tag, machines }))
    .sort((a, b) => a.tag.localeCompare(b.tag));
}
