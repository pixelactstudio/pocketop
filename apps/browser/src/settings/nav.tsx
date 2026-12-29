// The chips on the tab Settings of a machine.
import { Link } from '@tanstack/react-router';

import { useScreen } from '../context.ts';

const PARTS = [
  ['general', '/machines/$id/settings', 'General'],
  ['recording', '/machines/$id/settings/recording', 'Recording'],
  ['about', '/machines/$id/settings/about', 'About'],
] as const;

export function SettingsNav({ at }: { at: (typeof PARTS)[number][0] }) {
  const { machine } = useScreen();
  return (
    <nav className="chips" aria-label="Settings">
      {PARTS.map(([part, to, words]) => (
        <Link key={part} to={to} params={{ id: machine.id }} activeOptions={{ exact: true }} aria-current={part === at ? 'true' : undefined}>
          {words}
        </Link>
      ))}
    </nav>
  );
}
