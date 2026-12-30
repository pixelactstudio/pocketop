import { clean } from './check.ts';

export type PairingLink = {
  /** `host:port`, in the order to try them. */
  hosts: string[];
  fingerprint: string;
  code: string;
  name: string;
};

const HOST = /^(\[[0-9a-fA-F:.]{2,45}\]|[A-Za-z0-9.-]{1,253}):(\d{1,5})$/;

export function splitHost(text: string): { host: string; port: number } | null {
  const [, host, digits] = HOST.exec(text) ?? [];
  const port = Number(digits);
  if (!host || port < 1 || port > 65535) return null;
  return { host: host.replace(/^\[|\]$/g, ''), port };
}

/** Machines in one link. Codes that anybody can scan hold about ten. */
const MOST = 64;

const encoded = (text: string) => encodeURIComponent(text).replace(/%3A/g, ':').replace(/%2C/g, ',').replace(/%3B/g, ';');

/** The link of `pocketop pair` for one machine. */
export function pairingLink({ hosts, fingerprint, code, name }: PairingLink): string {
  const addresses = hosts.map((host) => `&h=${encoded(host)}`).join('');
  return `pocketop://pair?v=1${addresses}&f=${fingerprint}&c=${code}&n=${encodeURIComponent(name)}`;
}

/**
 * One link for several machines, which a new device opens once. Each part is the fingerprint, the code,
 * the addresses with `;` in between, and the name.
 */
export function sharedLink(links: PairingLink[]): string {
  if (links.length === 1) return pairingLink(links[0]!);
  const parts = links.map(({ hosts, fingerprint, code, name }) => [fingerprint, code, hosts.join(';'), name].join(','));
  return `pocketop://pair?v=2${parts.map((part) => `&m=${encoded(part)}`).join('')}`;
}

/** Reads a link for one machine or for several. A string says what is wrong with it. */
export function parsePairingLinks(text: string): PairingLink[] | string {
  const query = /^pocketop:\/\/pair\/?\?(.*)$/i.exec(text.trim())?.[1] ?? '';
  const parts = new URLSearchParams(query);
  if (parts.get('v') !== '2') {
    const link = parsePairingLink(text);
    return typeof link === 'string' ? link : [link];
  }
  const machines = parts.getAll('m').slice(0, MOST);
  const links = machines.map((machine) => {
    // Only a name can have a comma of its own.
    const [, fingerprint = '', code = '', hosts = '', name = ''] = /^([^,]*),([^,]*),([^,]*),(.*)$/s.exec(machine) ?? [];
    return parsePairingLink(pairingLink({ hosts: hosts.split(';'), fingerprint, code, name }));
  });
  const problem = links.find((link) => typeof link === 'string');
  if (problem || links.length === 0) return problem ?? 'The link is incomplete. Copy all of it, or scan the QR code instead.';
  return links as PairingLink[];
}

/** Reads what the QR code and the link contain. A string says what is wrong with it. */
export function parsePairingLink(text: string): PairingLink | string {
  const query = /^pocketop:\/\/pair\/?\?(.*)$/i.exec(text.trim())?.[1];
  if (!query || query.length > 4096) {
    return 'This is not a Pocketop pairing link. Run “pocketop pair” on the machine to get one.';
  }
  const parts = new URLSearchParams(query);
  if (parts.get('v') !== '1') {
    return 'This link was made by a newer version of Pocketop. Update this app, then try again.';
  }
  const hosts = parts.getAll('h');
  const fingerprint = parts.get('f') ?? '';
  const code = parts.get('c') ?? '';
  const complete =
    hosts.length > 0 &&
    hosts.length <= 8 &&
    hosts.every((host) => splitHost(host)) &&
    /^[\w-]{43}$/.test(fingerprint) &&
    /^[\w-]{22}$/.test(code);
  if (!complete) {
    return 'The link is incomplete. Copy all of it, or scan the QR code instead.';
  }
  return { hosts, fingerprint, code, name: clean(parts.get('n') ?? '') || hosts[0]! };
}
