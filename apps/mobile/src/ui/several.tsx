// One machine of a link that has several, before, while and after it is added.
import type { Added } from '../lib/sharing.ts';
import { Result } from './alerts.tsx';
import { ListRow } from './rows.tsx';

export function MachineToAdd({
  name,
  second,
  adding = false,
  added,
}: {
  name: string;
  second: string;
  adding?: boolean;
  added?: Added;
}) {
  if (adding) return <Result kind="working" text={`Adding ${name}`} />;
  if (added === undefined) return <ListRow icon="machine" title={name} second={second} />;
  if (typeof added !== 'string') return <Result kind="wrong" text={`${name}: ${added.why}`} />;
  return <Result kind="good" text={added === 'again' ? `${name} was here already, and is paired again` : `${name} added`} />;
}
