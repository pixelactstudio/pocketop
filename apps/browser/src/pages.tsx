// The pages that are not about a machine: without a login, without a page, after a mistake.
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { LogoMark, Words } from './parts.tsx';
import type { Session } from './session.ts';
import { useTitle } from './use.ts';
import { SIGN_IN_HELP, WEB_COMMAND } from './words.ts';

export const Message = ({ title, text, children }: { title: string; text?: string; children?: ReactNode }) => (
  <div className="sheet flex flex-col items-start gap-3 px-4 py-10 min-[600px]:px-8">
    <h1>{title}</h1>
    {text ? (
      <p className="max-w-[34rem] text-base leading-6 text-quiet">
        <Words text={text} />
      </p>
    ) : null}
    {children}
  </div>
);

/** An address that leads nowhere. */
export function NoPage({ title }: { title: string }) {
  useTitle(title);
  return (
    <Message title={title}>
      <Link to="/" className="button">
        All machines
      </Link>
    </Message>
  );
}

/** A page with only the name on top, where there is no machine to show. */
export const Bare = ({ children }: { children?: ReactNode }) => (
  <>
    <header className="top">
      <span className="brand">
        <LogoMark size={22} />
        <span>Pocketop</span>
      </span>
    </header>
    <main>{children}</main>
  </>
);

type Why = Extract<Session, { is: 'out' }>['why'] | 'checking';

const TITLES: Record<Why, string> = {
  none: 'Open Pocketop with a link',
  link: 'This link was already used or is too old',
  ended: 'You are signed out',
  'signed-out': 'You are signed out',
  server: 'Pocketop web does not answer',
  checking: 'Signing in',
};

export const Welcome = ({ why }: { why: Why }) => (
  <Bare>
    <Message
      title={TITLES[why]}
      text={why === 'checking' ? undefined : why === 'server' ? `Run \`${WEB_COMMAND}\` on the computer again, then reload this page.` : SIGN_IN_HELP}
    />
  </Bare>
);

export const Broken = () => (
  <Message title="Something went wrong on this page" text="Reload the page to try again.">
    <button className="button" onClick={() => location.reload()}>
      Reload
    </button>
  </Message>
);
