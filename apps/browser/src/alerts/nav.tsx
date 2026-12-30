// The chips that change between the pages of the alerts, and the button of the page beside them.
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { useScreen } from '../context.ts';
// The chips of "Running": their look, and how they stay on one line on a phone.
import '../running/running.css';

const PARTS = [
  ['now', '/machines/$id/alerts', 'Now'],
  ['past', '/machines/$id/alerts/past', 'Past'],
  ['rules', '/machines/$id/alerts/rules', 'Rules'],
  ['receivers', '/machines/$id/alerts/receivers', 'Receivers'],
] as const;

export function AlertsNav({ at, action }: { at: (typeof PARTS)[number][0]; action?: ReactNode }) {
  const { machine } = useScreen();
  return (
    <div className="alerts-bar">
      <nav className="chips running-nav" aria-label="Alerts">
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
      {action}
    </div>
  );
}
