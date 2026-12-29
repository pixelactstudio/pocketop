// What to say about a machine that cannot be reached: what each address answered, and what to check.
import { placeOf } from '@pocketop/client/addresses.ts';
import type { Tried } from '@pocketop/client/connection.ts';
import { splitHost } from '@pocketop/client/link.ts';

const ANSWERS: Record<string, string> = {
  network: 'No answer',
  certificate: 'Another computer',
  limit: 'Too many attempts',
  protocol: 'Not understood',
};

export const answerOf = ({ reason }: Tried): string => ANSWERS[reason] ?? 'Refused';

export const addressOf = ({ host }: Tried): string => splitHost(host)?.host ?? host;

export type Check = { icon: 'laptop' | 'network' | 'service' | 'ports' | 'updates' | 'clock'; title: string; second?: string };

export function checksFor(name: string, tried: readonly Tried[]): Check[] {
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
  const inTailnet = tried.filter((one) => placeOf(addressOf(one)) === 'tailscale').length;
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
