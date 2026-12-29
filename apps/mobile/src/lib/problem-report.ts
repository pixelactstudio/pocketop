// The issue on GitHub that "Report a problem" begins. Everybody can read it, so it only gets
// versions, and no text that came from a machine.
import { listed } from '@pocketop/client/format.ts';

import { isVersion } from './update.ts';

const ISSUE = 'https://github.com/pixelactstudio/pocketop/issues/new';

export type There = { system: string; version: string };

/** The kind of system without its name and version, which somebody may have changed. */
const kindOf = (system: string): string => (/^windows/i.test(system) ? 'Windows' : /^macos/i.test(system) ? 'macOS' : 'Linux');

/** `[['Linux', '0.2.0 and 0.1.1'], ['Windows', '0.2.0']]`. */
export function servicesOf(machines: readonly There[]): [kind: string, versions: string][] {
  return ['Linux', 'Windows', 'macOS'].flatMap((kind): [string, string][] => {
    const versions = machines.filter(({ system }) => kindOf(system) === kind).map(({ version }) => (isVersion(version) ? version : 'another version'));
    return versions.length ? [[kind, listed([...new Set(versions)].sort().reverse())]] : [];
  });
}

/** The fields are those of `.github/ISSUE_TEMPLATE/bug.yml`. */
export function issueLink({ app, android, machines }: { app: string; android: string; machines: readonly There[] }): string {
  const services = servicesOf(machines).map(([kind, versions]) => `Service on ${kind}: ${versions}`);
  const fields = {
    template: 'bug.yml',
    where: 'Android app',
    phone: `${android}, Pocketop ${app}`,
    report: services.join('\n'),
  };
  const query = Object.entries(fields).filter(([, value]) => value);
  return `${ISSUE}?${query.map(([name, value]) => `${name}=${encodeURIComponent(value)}`).join('&')}`;
}
