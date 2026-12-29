// The heads of a screen: a page below a tab, and the sections on it.
import { clean } from '@pocketop/client/check.ts';
import { Link, type LinkProps, useMatches } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { useTitle } from '../use.ts';

const ROOTS = {
  overview: { to: '/machines/$id', words: 'Overview' },
  history: { to: '/machines/$id/history', words: 'History' },
  running: { to: '/machines/$id/running', words: 'Running' },
  alerts: { to: '/machines/$id/alerts', words: 'Alerts' },
  settings: { to: '/machines/$id/settings', words: 'Settings' },
} as const;

export type Head = {
  /** Also names the window. */
  title: string;
  second?: ReactNode;
  /** Buttons on the right. */
  actions?: ReactNode;
};

/** The head of a page that stands below a tab, such as "CPU". `back` is the tab unless given. */
export function PageHead({ title, second, actions, back }: Head & { back?: LinkProps }) {
  const { machine } = useScreen();
  const tab = useMatches({ select: (matches) => matches.at(-1)!.staticData.tab }) ?? 'overview';
  useTitle(`${title} · ${clean(machine.name)}`);
  const root = ROOTS[tab];
  return (
    <header className="page-head">
      <Link
        {...(back ?? { to: root.to, params: { id: machine.id } })}
        className="icon-button"
        aria-label={back ? 'Back' : `Back to ${root.words}`}
      >
        <Icon name="back" />
      </Link>
      <div className="words">
        <h2>{title}</h2>
        {second ? <p className="quiet">{second}</p> : null}
      </div>
      {actions ? <div className="actions">{actions}</div> : null}
    </header>
  );
}

/** A section: its name, what stands beside it, and below it `children`. */
export const Section = ({
  title,
  aside,
  className = '',
  children,
}: {
  title: string;
  /** Right of the name, such as a count or a button. */
  aside?: ReactNode;
  className?: string;
  children?: ReactNode;
}) => (
  <section className={`section ${className}`}>
    <div className="section-head">
      <h2>{title}</h2>
      {aside ? <div className="aside">{aside}</div> : null}
    </div>
    {children}
  </section>
);
