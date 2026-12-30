// The frame around every screen of one machine: the head, the tabs and what is wrong. A screen only
// draws what stands below them, and gets the rest with `useScreen`.
import { clean } from '@pocketop/client/check.ts';
import { clock, uptime } from '@pocketop/client/format.ts';
import { repeated } from '@pocketop/client/said.ts';
import { Link, Outlet, useLocation, useMatches, useParams } from '@tanstack/react-router';
import { Suspense, useContext, useLayoutEffect, useState } from 'react';

import { useShown } from './alerts/ignored.ts';
import { ScreenContext, useApp } from './context.ts';
import { Question, SshSaid } from './machines/question.tsx';
import { Gone, type Removed, RemovedContext } from './machines/removed.tsx';
import { NoPage } from './pages.tsx';
import { Icon, SystemLine, Words } from './parts.tsx';
import type { Machine } from './session.ts';
import { ShellContext } from './shell.tsx';
import { useMachine, useNow, useStatus } from './use.ts';
import { TROUBLE, troubleOf, troubleSaid } from './words.ts';

export type Tab = 'overview' | 'history' | 'running' | 'alerts' | 'settings';

declare module '@tanstack/react-router' {
  interface StaticDataRouteOption {
    /** Which tab a page of a machine stands under. */
    tab?: Tab;
    /** Before the name of the machine in the title of the window. */
    title?: string;
    /** Stands beside its list where there is room, see `ListDetail`. */
    detail?: boolean;
    /** Says itself when the machine was last seen. */
    saysSeen?: boolean;
  }
}

/** What the head of a page shows: the uptime, and whether it has values at all. */
const NEEDS = { cpu: true, memory: true, disks: true };

const TABS = [
  { tab: 'overview', label: 'Overview', to: '/machines/$id' },
  { tab: 'history', label: 'History', to: '/machines/$id/history' },
  { tab: 'running', label: 'Running', to: '/machines/$id/running' },
  { tab: 'alerts', label: 'Alerts', to: '/machines/$id/alerts' },
  { tab: 'settings', label: 'Settings', to: '/machines/$id/settings' },
] as const;

export function MachineFrame() {
  const { id } = useParams({ strict: false });
  const { machines } = useApp();
  const [removed, setRemoved] = useState<Removed | null>(null);
  if (removed && removed.id === id) return <Gone {...removed} />;
  const machine = machines.find((one) => one.id === id);
  if (!machine) return <NoPage title={TROUBLE.unknown.title} />;
  return (
    <RemovedContext value={setRemoved}>
      <Frame key={machine.id} machine={machine} />
    </RemovedContext>
  );
}

function Frame({ machine }: { machine: Machine }) {
  const { connection, state } = useMachine(machine.id, NEEDS);
  const { machines } = useApp();
  const { isListOpen, openList } = useContext(ShellContext);
  const online = state.status === 'online';
  const now = useNow(10_000);
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const { live, alerts, permissions } = state;
  const name = clean(machine.name);

  const page = useMatches({ select: (matches) => matches.at(-1)!.staticData });
  const pathname = useLocation({ select: (location) => location.pathname });
  const tab = page.tab ?? 'overview';
  const title = page.title ? `${page.title} · ${name}` : name;
  // Before the effect of the screen, which may name what it shows.
  useLayoutEffect(() => {
    document.title = `${title} · Pocketop`;
  }, [title, pathname]);

  const hasValues = live.memory !== null;
  const at = live.time ? clock(live.time) : '';
  /** The page has nothing to say but why. While it connects again, the last values stay, greyed. */
  const gone = !!trouble && (trouble !== 'connecting' || !hasValues);
  const old = !!trouble;
  const said = trouble ? troubleSaid(trouble, machine.id === 'this' ? null : name) : null;
  const shown = useShown(machine.id, alerts);
  const count = online ? repeated(shown).length : 0;
  const isCritical = shown.some(({ severity }) => severity === 'critical');
  const canRetry = !!trouble && !['connecting', 'stopped', 'login', 'unknown', 'asking', 'moved'].includes(trouble);
  const sign = trouble === 'asking' ? 'security' : 'offline';

  return (
    <ScreenContext value={{ machine, connection, state, online, old, gone, now, permissions }}>
      <div className={`machine ${old ? 'is-old' : ''}`}>
        <div className="m-head">
          <Link to="/" className="icon-button back" aria-label="All machines">
            <Icon name="back" />
          </Link>
          <h1>
            {machines.length > 1 ? (
              <>
                <span className="plain">{name}</span>
                <button className="switch" aria-expanded={isListOpen} aria-controls="side" onClick={openList}>
                  {name}
                  <Icon name="unfold" size={18} />
                </button>
              </>
            ) : (
              name
            )}
          </h1>
          {status ? (
            <Link to="/machines/$id/settings/about" params={{ id: machine.id }} className="about" title="About this machine">
              <SystemLine system={clean(status.system)} kernel={status.kernel && clean(status.kernel)} />
            </Link>
          ) : null}
          {said ? (
            <span className="status quiet" role="status">
              {trouble === 'connecting' ? null : <Icon name={sign} size={16} />}
              {said.short}
              {trouble !== 'connecting' && at ? `, seen ${at}` : ''}
            </span>
          ) : (
            <>
              <span className="uptime quiet">Up {uptime(live.uptimeSecs)}</span>
              <Link to="/machines/$id/history/night" params={{ id: machine.id }} className="status" title="Night watch">
                <i className="live-dot" />
                Live
              </Link>
            </>
          )}
        </div>

        <nav className="tabs" aria-label={`Pages of ${name}`}>
          {TABS.map((one) => (
            <Link
              key={one.tab}
              to={one.to}
              params={{ id: machine.id }}
              activeOptions={{ exact: true }}
              aria-current={tab === one.tab ? 'true' : undefined}
            >
              {one.label}
              {one.tab === 'alerts' && count ? (
                <span className={isCritical ? 'count critical' : 'count'}>
                  <span className="sr">, </span>
                  {count}
                  <span className="sr"> firing</span>
                </span>
              ) : null}
            </Link>
          ))}
        </nav>

        {gone ? (
          <div className={trouble === 'certificate' ? 'gone-head danger' : 'gone-head'}>
            <div className="state">
              {trouble === 'connecting' ? null : <Icon name={trouble === 'certificate' ? 'critical' : sign} size={24} />}
              <span>{said!.title}</span>
            </div>
            {state.ask ? (
              <Question ask={state.ask} destination={machine.ssh} />
            ) : (
              <>
                <p className="quiet">
                  <Words text={said!.help} />
                </p>
                <SshSaid trouble={trouble!} detail={state.detail} destination={machine.ssh} />
              </>
            )}
            {hasValues && tab !== 'overview' && !page.saysSeen ? <p className="quiet">What you see is from {at}.</p> : null}
            {canRetry ? (
              <span className="actions">
                {trouble === 'revoked' ? (
                  <Link to="/add" className="button">
                    Add it again
                  </Link>
                ) : null}
                <button className="button" onClick={() => connection.start()}>
                  Try again
                </button>
              </span>
            ) : null}
          </div>
        ) : null}

        {/* The settings are there also without values: name, connection and removing. */}
        {gone && !hasValues && tab !== 'settings' ? (
          <div className="sheet" />
        ) : (
          <Suspense fallback={<div className="sheet" />}>
            <Outlet />
          </Suspense>
        )}
      </div>
    </ScreenContext>
  );
}
