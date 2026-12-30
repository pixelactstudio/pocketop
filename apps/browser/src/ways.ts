// The ways to a machine, and which one is in use: its addresses, and SSH.
import { placeName } from '@pocketop/client/addresses.ts';
import { clean } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { splitHost } from '@pocketop/client/link.ts';

import type { Machine } from './session.ts';

/** `name` is such as `Tailscale` or `SSH`, and `to` where each one of them leads. */
export type Way = { name: string; to: { text: string; isUsed: boolean }[] };

/** The one in use comes first, also among the addresses of one network. */
export function waysTo({ hosts, ssh }: Machine, { status, device, via }: Pick<State, 'status' | 'device' | 'via'>): Way[] {
  const used = status === 'online' ? via : null;
  const isSsh = device === 'ssh';
  const ways = new Map<string, Way['to']>();
  const add = (name: string, text: string, isUsed: boolean) =>
    ways.set(name, [...(ways.get(name) ?? []), { text: clean(text), isUsed }].sort((a, b) => +b.isUsed - +a.isUsed));
  // The list can be older than the connection, which may have found another address.
  const all = used && !isSsh ? new Set([used, ...(hosts ?? [])]) : (hosts ?? []);
  for (const host of all) add(placeName(splitHost(host)?.host ?? host) ?? 'Direct', host, !isSsh && host === used);
  if (ssh) add('SSH', ssh, isSsh && !!used);
  return [...ways].map(([name, to]) => ({ name, to })).sort((a, b) => +!!b.to[0]?.isUsed - +!!a.to[0]?.isUsed);
}

/** `Tailscale`, or `Tailscale, also SSH`. Null while none is in use, and for this computer. */
export function waysWords(ways: Way[]): string | null {
  const [used, ...others] = ways;
  if (!used?.to[0]?.isUsed) return null;
  return others.length > 0 ? `${used.name}, also ${others.map(({ name }) => name).join(', ')}` : used.name;
}
