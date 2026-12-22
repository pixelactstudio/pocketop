/** How to run a command that only an administrator may run. `system` is what the machine calls itself. */
export function asAdministrator(command: string, system: string): { where: string; command: string } {
  return system.startsWith('Windows')
    ? { where: 'On the machine, open a terminal as administrator and run:', command }
    : { where: 'On the machine, run:', command: `sudo ${command}` };
}
