import type { Event, Port } from '@pocketop/protocol';

import { splitHost } from './link.ts';

/** Where an address leads: nowhere else, into a private network, or to the internet. */
export type Place = 'machine' | 'tailscale' | 'private' | 'all' | 'public';

export const PLACES: Record<Exclude<Place, 'machine'>, string> = {
  tailscale: 'Tailscale',
  private: 'Local network',
  all: 'All networks',
  public: 'Internet',
};

/** Reads an address, also one in brackets, with a zone, or an IPv4 one inside of IPv6. */
export function placeOf(address: string): Place {
  const text = address.replace(/^\[|\]$/g, '').replace(/%.*$/, '').toLowerCase();
  const inside = /^::ffff:(\d+\.\d+\.\d+\.\d+)$/.exec(text)?.[1] ?? text;
  const parts = inside.split('.').map(Number);
  if (parts.length === 4 && parts.every((part) => part >= 0 && part <= 255)) {
    const [a, b] = parts as [number, number];
    if (parts.every((part) => part === 0)) return 'all';
    if (a === 127) return 'machine';
    if (a === 100 && b >= 64 && b < 128) return 'tailscale';
    const isPrivate = a === 10 || (a === 172 && b >= 16 && b < 32) || (a === 192 && b === 168);
    return isPrivate || (a === 169 && b === 254) ? 'private' : 'public';
  }
  // Windows and others write `*` for every address.
  if (text === '::' || text === '*' || text === '') return 'all';
  if (text === '::1') return 'machine';
  if (/^fd7a:115c:a1e0(:|$)/.test(text)) return 'tailscale';
  return /^(f[cd][0-9a-f]{2}|fe[89ab][0-9a-f]):/.test(text) ? 'private' : 'public';
}

/** The name of an address that is not in the internet: `Tailscale` or `Local network`. */
export function placeName(address: string): string | null {
  const place = placeOf(address);
  return place === 'tailscale' || place === 'private' ? PLACES[place] : null;
}

/** `Direct, 192.168.1.20` or `Tailscale, 100.84.12.31`, from the `host` of the state. */
export function wayTo(host: string): string {
  const address = splitHost(host)?.host ?? host;
  return `${placeOf(address) === 'tailscale' ? 'Tailscale' : 'Direct'}, ${address}`;
}

/** In which order to try the addresses of a machine: first the one that led to it the last time. */
export function lastFirst(hosts: string[], last: string | null | undefined): string[] {
  return last && hosts.includes(last) ? [last, ...hosts.filter((host) => host !== last)] : hosts;
}

export type OpenPort = Port & {
  /** When it was opened, if that was recorded. */
  opened: number | null;
};

export type PortGroup = {
  /** Who can reach these: everybody, one network, or only the machine. */
  place: Place;
  /** Where they listen, such as `0.0.0.0` and `::`. */
  addresses: string[];
  ports: OpenPort[];
};

const ORDER: Place[] = ['all', 'public', 'private', 'tailscale', 'machine'];

/** A port that is open for IPv4 and IPv6 counts once. `events` are those of the kind `port`. */
export function groupPorts(ports: Port[], events: Event[] = []): PortGroup[] {
  const groups = new Map<Place, PortGroup & { known: Set<string> }>();
  for (const port of ports) {
    const place = placeOf(port.address);
    let group = groups.get(place);
    if (!group) groups.set(place, (group = { place, addresses: [], ports: [], known: new Set() }));
    if (!group.addresses.includes(port.address)) group.addresses.push(port.address);
    const key = `${port.protocol} ${port.port} ${port.process}`;
    if (group.known.has(key)) continue;
    group.known.add(key);
    group.ports.push({ ...port, opened: openedAt(port, place, events) });
  }
  return ORDER.flatMap((place) => {
    const group = groups.get(place);
    if (!group) return [];
    return [{ place, addresses: group.addresses, ports: group.ports.sort((a, b) => a.port - b.port) }];
  });
}

/** What runs at the start of a machine opens its ports then, which is nothing new. */
const STARTS = 10 * 60_000;

/** Opened since the day before, and not because the machine started. `booted` is when it did. */
export const isFresh = ({ opened }: OpenPort, yesterday: number, booted: number): boolean =>
  opened !== null && opened >= yesterday && opened > booted + STARTS;

export type ProgramPorts = { ports: OpenPort[]; protocols: string; /** Such as `443, 8443, 10000 to 10003`. */ numbers: string };

/** One entry for each program, in the order of its first port. `ownerOf` tells its container or service. */
export function byProgram(ports: OpenPort[], ownerOf: (port: OpenPort) => string | null | undefined = () => null): ProgramPorts[] {
  const found = new Map<string, OpenPort[]>();
  for (const port of ports) {
    const key = JSON.stringify([port.process, ownerOf(port) ?? null]);
    found.set(key, [...(found.get(key) ?? []), port]);
  }
  return [...found.values()].map((own) => ({
    ports: own,
    protocols: [...new Set(own.map(({ protocol }) => protocol))].sort().join(', '),
    numbers: numbersOf(own),
  }));
}

function numbersOf(ports: OpenPort[]): string {
  const runs: [from: number, to: number][] = [];
  for (const number of [...new Set(ports.map(({ port }) => port))].sort((a, b) => a - b)) {
    const last = runs.at(-1);
    if (last && last[1] === number - 1) last[1] = number;
    else runs.push([number, number]);
  }
  return runs
    .flatMap(([from, to]) => (to - from > 1 ? [`${from} to ${to}`] : [...new Set([from, to])].map(String)))
    .join(', ');
}

/** The agent writes `node opened TCP port 3000 to the network` or `to this machine`. */
function openedAt({ protocol, port }: Port, place: Place, events: Event[]): number | null {
  const subject = `${protocol.toUpperCase()} port ${port}`;
  const end = `opened ${subject} to ${place === 'machine' ? 'this machine' : 'the network'}`;
  const times = events
    .filter((event) => event.kind === 'port' && event.subject === subject && event.message.includes(end))
    .map(({ time }) => time);
  return times.length > 0 ? Math.max(...times) : null;
}
