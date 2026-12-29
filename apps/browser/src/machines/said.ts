// The words and commands of the pages about the machines. No React, so that they can be tested.
import { UPDATE } from '@pocketop/client/admin.ts';
import { parsePairingLink } from '@pocketop/client/link.ts';
import type { Permissions } from '@pocketop/protocol';
import { LINK_COMMAND } from '../words.ts';

/** What a machine can allow a device on top of looking, in the words of `pocketop pair`. */
export const RIGHTS = [
  { key: 'kill', name: 'End processes', hint: 'Needs the helper on the machine.' },
  { key: 'services', name: 'Restart services', hint: 'Needs the helper on the machine.' },
  { key: 'alerts', name: 'Change alerts', hint: 'Rules, receivers and quiet hours, so it can also silence alerts.' },
  { key: 'logs', name: 'Read the log', hint: 'Of the whole system, which can hold passwords.' },
  { key: 'settings', name: 'Change what is recorded', hint: 'And for how long, which can delete history.' },
] as const satisfies readonly { key: keyof Permissions; name: string; hint: string }[];

export type System = 'Linux' | 'Windows' | 'macOS';

/** Rights need an administrator: `sudo`, and on Windows a terminal that was opened as one. */
export function pairCommand(rights: Partial<Permissions>, system: System): string {
  const flags = RIGHTS.filter(({ key }) => rights[key])
    .map(({ key }) => ` --allow-${key}`)
    .join('');
  return `${flags && system !== 'Windows' ? 'sudo ' : ''}pocketop pair${flags}`;
}

/** The same command installs and updates. */
export const INSTALL: Record<System, string> = { Linux: UPDATE.unix, Windows: UPDATE.windows, macOS: UPDATE.unix };

/** Why a text is no pairing link, or null. The app's words name what only a phone can do. */
export function linkProblem(text: string): string | null {
  const link = parsePairingLink(text);
  if (typeof link !== 'string') return null;
  return link.replace(', or scan the QR code instead', '').replace('Update this app', 'Update Pocketop on this computer');
}

export type Problem = {
  title: string;
  help: string;
  commands?: string[];
  /** A warning about security, which looks like one. */
  isDanger?: boolean;
};

/** Why a machine was not added, from the `error` of the server. `name` and `hosts` are the link's. */
export function addProblem(error: string, name: string, hosts: string): Problem {
  switch (error) {
    case 'old':
      return {
        title: 'This browser may not add machines any more',
        help: `Run \`${LINK_COMMAND}\` on the computer that serves this page and open the new link. Then make a new pairing link.`,
        commands: [LINK_COMMAND],
      };
    case 'link':
      return { title: 'This link cannot be used', help: 'Run `pocketop pair` on the machine and paste all of the link that it shows.' };
    case 'offline':
      return {
        title: `${name} does not answer`,
        help: `Nothing answered at ${hosts}. Check that it is on, that Pocketop runs on it, and that this computer reaches it, for example in the same network or over Tailscale. A firewall on it can block the port. Then try again.`,
      };
    case 'code':
      return {
        title: 'The code does not work',
        help: 'It was already used or is older than five minutes. Run `pocketop pair` on the machine again and paste the new link.',
        commands: ['pocketop pair'],
      };
    case 'certificate':
      return {
        title: 'Warning: something else answers at this address',
        help: `What answered at ${hosts} does not have the certificate that the link names. Nothing was sent to it, and nothing was saved here. This happens when Pocketop was installed again on the machine after it made the link. It also happens when another computer answers at that address, by mistake or to pass for your machine. Do not try again before you know which it is. Then run \`pocketop pair\` on the machine itself and paste the new link.`,
        isDanger: true,
      };
    case 'limit':
      return { title: 'Too many attempts', help: `${name} takes no more attempts for now. Wait a minute, then try again.` };
    case 'version':
      return {
        title: `${name} and this computer do not speak the same version`,
        help: 'Update Pocketop on both, then make a new link. The first command is for Linux and macOS, the second for Windows.',
        commands: [UPDATE.unix, UPDATE.windows],
      };
    case 'state':
      return { title: 'Pocketop web cannot use its files', help: 'The terminal where `pocketop web` runs says which file and why.' };
    case 'network':
      return { title: 'Pocketop web does not answer', help: `Run \`${LINK_COMMAND}\` on the computer again. Then try again.` };
    default:
      return {
        title: 'Pairing did not work',
        help: 'Look at the terminal where `pocketop web` runs, and at the log of Pocketop on the machine. Then try with a new link.',
      };
  }
}
