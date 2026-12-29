// The list of machines: in which order, and which of them.
import type { Status } from './connection.ts';

/** The dot of a machine. Full while the worst alert was not seen. An info has none. */
export type Mark = { severity: 'critical' | 'warning'; isNew: boolean };

export type Listed = { name: string; tags: string[]; status: Status; mark: Mark | null };

/** Critical, warning, then by name, and offline last. As given once the user has arranged them. */
export function inOrder<T extends Listed>(machines: T[], arranged = false): T[] {
  if (arranged) return [...machines];
  const byName = (a: T, b: T) => a.name.localeCompare(b.name);
  const rank = ({ status, mark }: T) => {
    if (status === 'offline' || status === 'refused') return 3;
    return mark === null ? 2 : mark.severity === 'critical' ? 0 : 1;
  };
  return [...machines].sort((a, b) => rank(a) - rank(b) || byName(a, b));
}

/** `ids` with `id` at the place where `target` is. */
export function movedTo(ids: string[], id: string, target: string): string[] {
  const to = ids.indexOf(target);
  if (to < 0 || !ids.includes(id)) return ids;
  const next = ids.filter((one) => one !== id);
  next.splice(to, 0, id);
  return next;
}

/** Where the row from `from` lands after a drag of `dy`: past a row once past its middle. */
export function slotAt(heights: number[], from: number, dy: number): number {
  const step = Math.sign(dy);
  let to = from;
  let passed = 0;
  while (step !== 0) {
    const next = heights[to + step];
    if (next === undefined || Math.abs(dy) <= passed + next / 2) break;
    passed += next;
    to += step;
  }
  return to;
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
