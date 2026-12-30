// The chips that change between the lists of what runs.
import { Link } from '@tanstack/react-router';

import { useScreen } from '../context.ts';

const PARTS = [
  ['programs', '/machines/$id/running', 'Processes'],
  ['services', '/machines/$id/running/services', 'Services'],
  ['containers', '/machines/$id/running/containers', 'Containers'],
  ['ports', '/machines/$id/running/ports', 'Ports'],
  ['logs', '/machines/$id/logs', 'Logs'],
] as const;

export function RunningNav({ at }: { at: (typeof PARTS)[number][0] }) {
  const { machine } = useScreen();
  return (
    <nav className="chips running-nav" aria-label="What runs">
      {PARTS.map(([part, to, words]) => (
        <Link
          key={part}
          to={to}
          params={{ id: machine.id }}
          activeOptions={{ exact: true, includeSearch: false }}
          // Also while the details of one entry are open, which is another address.
          aria-current={part === at ? 'true' : undefined}
        >
          {words}
        </Link>
      ))}
    </nav>
  );
}
