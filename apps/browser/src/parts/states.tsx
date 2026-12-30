// What a screen shows instead of its content: not there yet, nothing there, failed, not allowed,
// too old.
import { allowCommand, asAdministrator, deviceWord, NEEDED, UPDATE } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import { readable } from '@pocketop/client/rules.ts';
import type { Needs, Permissions } from '@pocketop/protocol';
import { type ReactNode, useContext } from 'react';

import { ScreenContext, useApp, useScreen } from '../context.ts';
import { Icon, Words } from '../parts.tsx';
import { isByAccount, isByPerson, MORE_RIGHTS } from '../session.ts';
import { type Asked, useStatus } from '../use.ts';
import { Facts } from './rows.tsx';
import { say } from './toast.tsx';

/** What has not come yet, as high as what comes, so that nothing jumps. */
export const Waiting = ({ rows = 5, height }: { rows?: number; height?: number }) => (
  <div className="waiting" role="status" style={height ? { height } : undefined}>
    <span className="sr">Reading</span>
    {height
      ? null
      : Array.from({ length: rows }, (_, i) => (
          <div key={i} className="item" aria-hidden="true">
            <i className="circle" />
            <span className="words">
              <i />
              <i />
            </span>
          </div>
        ))}
  </div>
);

/** A sentence in place of a list or a graph: why it is empty. */
export const Nothing = ({ children }: { children: ReactNode }) => <p className="nothing quiet">{children}</p>;

/**
 * Whether a reading with these values has come. Until then an empty list says nothing about the
 * machine: it may only not have been asked yet, or the machine went away before it answered.
 */
export function useCame(need: keyof Needs): boolean {
  return useScreen().state.recent.at(-1)?.watched[need] === true;
}

export function NotYet() {
  return useScreen().online ? <Waiting /> : <Nothing>Shows when the machine is back.</Nothing>;
}

export const Failed = ({ text, onRetry }: { text: string; onRetry?: () => void }) => (
  <div className="failed">
    <p className="quiet" role="alert">
      <Words text={text} />
    </p>
    {onRetry ? (
      <button className="button" onClick={onRetry}>
        Try again
      </button>
    ) : null}
  </div>
);

/** What the machine was asked for with `useAsk`, or why it is not there. */
export function Answer<T>({
  of,
  rows,
  height,
  children,
}: {
  of: Asked<T>;
  rows?: number;
  height?: number;
  children: (data: T) => ReactNode;
}) {
  const { online } = useScreen();
  if (of.data !== undefined) return children(of.data);
  if (of.failed) return <Failed text={readable(of.failed)} onRetry={of.reload} />;
  if (!online) return <Nothing>Shows when the machine is back.</Nothing>;
  return <Waiting rows={rows} height={height} />;
}

/** A command to run on a computer, with a button that copies it. */
export const Command = ({ text, what = 'the command' }: { text: string; what?: string }) => (
  <div className="command">
    <code>
      {/* A flag stays in one piece: the line would otherwise break after its `--`. */}
      {text.split(/(--[\w-]+)/).map((part, i) => (i % 2 ? <span key={i} className="whitespace-nowrap">{part}</span> : part))}
    </code>
    <button
      className="icon-button"
      aria-label={`Copy ${what}`}
      title={`Copy ${what}`}
      onClick={() =>
        navigator.clipboard.writeText(text).then(
          () => say('Copied'),
          () => say('This browser did not copy it. Select the text and copy it.'),
        )
      }
    >
      <Icon name="copy" size={18} />
    </button>
  </div>
);

/** In place of a page that the machine's version does not know, see `state.tooOldFor`. */
export function TooOld({ says }: { says: string }) {
  const { machine, connection, online } = useScreen();
  const status = useStatus(connection, online);
  const name = clean(machine.name);
  return (
    <div className="note">
      <h2>Update Pocketop on {name}</h2>
      <p className="quiet">{says}</p>
      <Facts rows={[['This page needs', NEEDED], [`${name} has`, status && clean(status.version)]]} />
      <p className="quiet">Run the command that installed it once more on {name}. Config, history and paired devices stay.</p>
      <Command text={status?.system.startsWith('Windows') ? UPDATE.windows : UPDATE.unix} />
    </div>
  );
}

const MAY_NOT: Record<keyof Permissions, string> = {
  kill: 'This browser may not end processes',
  services: 'This browser may not restart services',
  alerts: 'This browser may not change alerts',
  logs: 'This browser may not read logs',
  settings: 'This browser may not change what is recorded',
  invite: 'This browser may not let other devices in',
};

/** Whether this browser may. Buttons for what it may not are left out, with `NotAllowed` instead. */
export function useMay(right: keyof Permissions): boolean {
  return !!useContext(ScreenContext)?.permissions[right];
}

/** Why this browser may not, and what to do about it. Stands where the buttons would. */
export function NotAllowed({ right }: { right: keyof Permissions }) {
  const { computer } = useApp();
  const { machine, connection, state, online, permissions } = useScreen();
  const status = useStatus(connection, online);
  if (isByAccount(machine, state.device)) {
    return (
      <div className="note">
        <h3>{MAY_NOT[right]}</h3>
        <p className="quiet">
          {machine.ssh
            ? `Over SSH, this browser may do what the account of ${clean(machine.ssh)} may do there, and that account may not.`
            : 'This page acts with your own rights, and your account may not.'}
        </p>
      </div>
    );
  }
  if (isByPerson(machine, state.device)) {
    return (
      <div className="note">
        <h3>{MAY_NOT[right]}</h3>
        <p className="quiet">
          <Words text={MORE_RIGHTS} />
        </p>
      </div>
    );
  }
  const device = deviceWord(state.device, `${clean(computer).slice(0, 55)}, browser`);
  const { where, command } = asAdministrator(allowCommand(device, permissions, right), status?.system ?? '');
  return (
    <div className="note">
      <h3>{MAY_NOT[right]}</h3>
      <p className="quiet">Only an administrator can permit it. {where}</p>
      <Command text={command} />
    </div>
  );
}
