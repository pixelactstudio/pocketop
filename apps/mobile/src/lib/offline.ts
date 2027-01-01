// What to say about a machine that cannot be reached: what each address answered, and what to check.
import { placeOf } from '@pocketop/client/addresses.ts';
import type { Status, Tried } from '@pocketop/client/connection.ts';
import { splitHost } from '@pocketop/client/link.ts';

const ANSWERS: Record<string, string> = {
  network: 'No answer',
  certificate: 'Another computer',
  limit: 'Too many attempts',
  protocol: 'Not understood',
};

export const answerOf = ({ reason }: Tried): string => ANSWERS[reason] ?? 'Refused';

export const addressOf = ({ host }: Tried): string => splitHost(host)?.host ?? host;

const isInTailnet = (host: string): boolean => placeOf(splitHost(host)?.host ?? host) === 'tailscale';

/**
 * Whether a machine waits for Tailscale, when that is off on this phone. One with other addresses too
 * gets the time to answer at those.
 */
export const needsTailscale = (status: Status, hosts: readonly string[]): boolean =>
  (status === 'offline' && hosts.some(isInTailnet)) ||
  (status === 'connecting' && hosts.length > 0 && hosts.every(isInTailnet));

export type Check = { icon: 'laptop' | 'network' | 'service' | 'ports' | 'updates' | 'clock'; title: string; second?: string; /** Tapping it opens Tailscale. */ opensTailscale?: boolean };

/** `isOff`: Tailscale is not connected on this phone. */
export function checksFor(name: string, tried: readonly Tried[], isOff = false): Check[] {
  const answered = (reason: string) => tried.some((one) => one.reason === reason);
  if (answered('limit')) {
    return [{ icon: 'clock', title: 'Wait a minute', second: `${name} takes no more attempts until then` }];
  }
  if (answered('protocol')) {
    return [{ icon: 'updates', title: 'Update this app and Pocketop there', second: 'They do not understand each other' }];
  }
  if (answered('certificate')) {
    return [
      { icon: 'ports', title: `Did ${name} get a new address?`, second: 'Another computer has the old one now' },
      { icon: 'service', title: 'Was Pocketop installed again there?', second: 'Then remove the machine here and pair again' },
      { icon: 'laptop', title: `Is ${name} on?` },
    ];
  }
  const inTailnet = tried.filter(({ host }) => isInTailnet(host)).length;
  if (isOff && inTailnet > 0) {
    return [
      { icon: 'network', title: 'Tailscale is off on this phone', second: 'Tap to turn it on', opensTailscale: true },
      { icon: 'laptop', title: `Is ${name} on and awake?`, second: 'A laptop sleeps when its lid is closed' },
      { icon: 'service', title: 'Does Pocketop run there?', second: `Run “pocketop status” on ${name}` },
    ];
  }
  return [
    { icon: 'laptop', title: `Is ${name} on and awake?`, second: 'A laptop sleeps when its lid is closed' },
    inTailnet > 0 && inTailnet === tried.length
      ? { icon: 'network', title: 'Is Tailscale on?', second: `On this phone, and on ${name}` }
      : {
          icon: 'network',
          title: 'Same network as this phone?',
          second: inTailnet > 0 ? 'Or is Tailscale on, here and there?' : undefined,
        },
    { icon: 'service', title: 'Does Pocketop run there?', second: `Run “pocketop status” on ${name}` },
  ];
}

/** `Trying again in 12 s`. */
export const nextTry = (next: number | null, now: number): string =>
  next === null || next <= now ? 'Trying now' : `Trying again in ${Math.ceil((next - now) / 1000)} s`;
