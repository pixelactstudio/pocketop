// What a screen shows instead of its content: not there yet, nothing there, failed, not allowed,
// too old.
import { allowCommand, asAdministrator, deviceWord, NEEDED, UPDATE } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import { readable } from '@pocketop/client/rules.ts';
import type { Needs, Permissions } from '@pocketop/protocol';
import { type ReactNode, useContext } from 'react';

import { ScreenContext, useApp, useScreen } from '../context.ts';
import { Icon, Words } from '../parts.tsx';
import { type Asked, useStatus } from '../use.ts';
import { Facts } from './rows.tsx';
import { say } from './toast.tsx';
import { LINK_COMMAND } from '../words.ts';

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
    <code>{text}</code>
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

/** What a page wants to do: a permission of the machine, or to add, rename and remove machines. */
export type Right = keyof Permissions | 'machines';

const MAY_NOT: Record<Right, string> = {
  kill: 'This browser may not end processes',
  services: 'This browser may not restart services',
  alerts: 'This browser may not change alerts',
  logs: 'This browser may not read logs',
  settings: 'This browser may not change what is recorded',
  machines: 'This browser may not add or change machines',
};

/** Whether this browser may. Buttons for what it may not are left out, with `NotAllowed` instead. */
export function useMay(right: Right): boolean {
  const { fresh } = useApp();
  const screen = useContext(ScreenContext);
  return right === 'machines' ? fresh : !!screen?.permissions[right];
}

/** Why this browser may not, and what to do about it. Stands where the buttons would. */
export function NotAllowed({ right }: { right: Right }) {
  const { fresh, control, machines } = useApp();
  const screen = useContext(ScreenContext);
  const status = useStatus(screen?.connection ?? null, !!screen?.online);
  // Reading logs and managing machines need no more than a new link.
  const isChange = right !== 'logs' && right !== 'machines';
  const login = !fresh ? (isChange ? '--control' : '') : isChange && !control ? '--control' : null;
  let why: ReactNode;
  if (login !== null) {
    why = <Words text={`Run \`${LINK_COMMAND}${login && ` ${login}`}\` on the computer that serves this page and open the new link.`} />;
  } else {
    if (!screen || right === 'machines') return null;
    const device = deviceWord(screen.state.device, `${clean(machines[0]!.name).slice(0, 55)}, browser`);
    const { where, command } = asAdministrator(allowCommand(device, screen.permissions, right), status?.system ?? '');
    return (
      <div className="note">
        <h3>{MAY_NOT[right]}</h3>
        <p className="quiet">Only an administrator can permit it. {where}</p>
        <Command text={command} />
      </div>
    );
  }
  return (
    <div className="note">
      <h3>{MAY_NOT[right]}</h3>
      <p className="quiet">{why}</p>
    </div>
  );
}
