// The commands that a face shows for what only the machine itself can do.
import type { Permissions } from '@pocketop/protocol';

/** Runs the installer once more. */
export const UPDATE = {
  unix: 'curl -fsSL https://pocketop.damnlabs.com/install.sh | sh',
  windows: 'irm https://pocketop.damnlabs.com/install.ps1 | iex',
};
/** The first version that knows all that the faces can show. */
export const NEEDED = '0.2.0';

/** How to run a command that only an administrator may run. `system` is what the machine calls itself. */
export function asAdministrator(command: string, system: string): { where: string; command: string } {
  return system.startsWith('Windows')
    ? { where: 'On the machine, open a terminal as administrator and run:', command }
    : { where: 'On the machine, run:', command: `sudo ${command}` };
}

/** Up to version 0.2, the command sets all permissions, so it repeats those that are already there. */
export function allowCommand(device: string, has: Permissions, missing: keyof Permissions): string {
  const permissions = { ...has, [missing]: true };
  return allow(device, RIGHTS.filter((name) => permissions[name]));
}

const RIGHTS = ['kill', 'services', 'alerts', 'logs', 'settings'] as const;

/** With every right, to leave out some. An older agent does not know the last two. */
export function allowAllCommand(device: string, level: number): string {
  return allow(device, level >= 2 ? RIGHTS : RIGHTS.slice(0, 3));
}

function allow(device: string, rights: readonly string[]): string {
  return `pocketop devices allow ${device} ${rights.map((name) => `--${name}`).join(' ')}`;
}
