// The commands that a face shows for what only the machine itself can do.
import type { Permissions, Telemetry } from '@pocketop/protocol';

/** Runs the installer once more. */
export const UPDATE = {
  unix: 'curl -fsSL https://pocketop.damnlabs.com/install.sh | sh',
  windows: 'irm https://pocketop.damnlabs.com/install.ps1 | iex',
};
/** The first version that knows all that the faces can show. */
export const NEEDED = '0.2.0';

/**
 * A name of a machine as one word of a command that somebody copies. A machine chooses its names, so
 * no shell may read any of one as more than a name. PowerShell also takes curly quotes as quotes.
 */
export const shellWord = (name: string): string =>
  /^[\w@.:-]+$/.test(name) ? name : `'${name.replace(/['\u2018-\u201b\u0000-\u001f]/g, '')}'`;

/**
 * How a command names this device: by its ID, and until the machine was reached once, by the name
 * that it was paired with. In double quotes, which every shell knows, without what one would read.
 */
export const deviceWord = (id: string, name: string): string => id || `"${name.replace(/[^\p{L}\p{N} .,_-]/gu, '')}"`;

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

const RIGHTS = ['kill', 'services', 'alerts', 'logs', 'settings', 'invite'] as const;

/** With every right, to leave out some. An older agent does not know the last ones. */
export function allowAllCommand(device: string, level: number): string {
  return allow(device, level >= 9 ? RIGHTS : RIGHTS.slice(0, level >= 2 ? 5 : 3));
}

function allow(device: string, rights: readonly string[]): string {
  return `pocketop devices allow ${device} ${rights.map((name) => `--${name}`).join(' ')}`;
}

/** Lets the agent read the socket of Docker. */
export const DOCKER_ACCESS = 'sudo usermod -aG docker pocketop && sudo systemctl restart pocketop';

/** What a machine says about its usage data and crash reports. */
export function telemetryWords({ usage, crashes, chosen, asks }: Telemetry): string {
  // One of the two can be on while the other one is not decided.
  if (!usage && !crashes && !chosen && asks !== false) return asks ? 'Not decided yet: sends nothing' : 'Sends nothing yet';
  if (usage && crashes) return 'Sends usage data and crash reports';
  return usage ? 'Sends usage data' : crashes ? 'Sends crash reports' : 'Sends nothing';
}
