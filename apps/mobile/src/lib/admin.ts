import type { Permissions } from '@pocketop/protocol';

/** How to run a command that only an administrator may run. `system` is what the machine calls itself. */
export function asAdministrator(command: string, system: string): { where: string; command: string } {
  return system.startsWith('Windows')
    ? { where: 'On the machine, open a terminal as administrator and run:', command }
    : { where: 'On the machine, run:', command: `sudo ${command}` };
}

/** The command sets all permissions, so it has to repeat those that are already there. */
export function allowCommand(device: string, has: Permissions, missing: keyof Permissions): string {
  const permissions = { ...has, [missing]: true };
  const names = (['kill', 'services', 'alerts'] as const).filter((name) => permissions[name]);
  return `pocketop devices allow ${device} ${names.map((name) => `--${name}`).join(' ')}`;
}
