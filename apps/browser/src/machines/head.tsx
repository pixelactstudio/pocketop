// The head of a page about the machines: they stand below no machine, so `PageHead` cannot be it.
import { Link, type LinkProps } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { Icon } from '../parts.tsx';
import { useTitle } from '../use.ts';

export function Head({
  title,
  second,
  actions,
  back = { to: '/' },
  backWords = 'All machines',
}: {
  title: string;
  second?: ReactNode;
  actions?: ReactNode;
  back?: LinkProps;
  backWords?: string;
}) {
  useTitle(title);
  return (
    <header className="machines-head">
      <Link {...back} className="icon-button" aria-label={backWords}>
        <Icon name="back" />
      </Link>
      <div className="words">
        <h1>{title}</h1>
        {second ? <p className="quiet">{second}</p> : null}
      </div>
      {actions ? <div className="actions">{actions}</div> : null}
    </header>
  );
}
