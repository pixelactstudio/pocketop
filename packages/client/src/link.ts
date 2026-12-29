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
