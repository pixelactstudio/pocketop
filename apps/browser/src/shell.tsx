// The top bar and the list of machines at the side, around every page of a signed-in browser.
import { clean } from '@pocketop/client/check.ts';
import { clock, share } from '@pocketop/client/format.ts';
import { fullest, percent } from '@pocketop/client/live.ts';
import { Link, Outlet, useParams } from '@tanstack/react-router';
import { createContext, useContext, useEffect, useRef, useState } from 'react';

import { useShown } from './alerts/ignored.ts';
import { useApp } from './context.ts';
import { List } from './list.tsx';
import { session } from './login.ts';
import { Icon, LogoMark, RingWithDot, SystemSign } from './parts.tsx';
import { ConfirmHost } from './parts/dialog.tsx';
import { Toasts } from './parts/toast.tsx';
import type { Machine } from './session.ts';
import { useFiringMachines, useMachine, useStatus } from './use.ts';
import { TROUBLE, troubleOf, worst } from './words.ts';

export const ShellContext = createContext({ search: '', isListOpen: false, openList: () => {}, isOldLink: false });

const SIDE_NEEDS = { cpu: true, memory: true, disks: true };

function SideItem({ machine, hidden }: { machine: Machine; hidden: boolean }) {
  const { connection, state } = useMachine(machine.id, SIDE_NEEDS);
  const online = state.status === 'online';
  const status = useStatus(connection, online);
  const alerts = useShown(machine.id, state.alerts);
  const trouble = troubleOf(state);
  const { live } = state;
  const disk = fullest(live);
  const seen = live.time && trouble !== 'connecting' ? `, seen ${clock(live.time)}` : '';
  return (
    <li hidden={hidden}>
      <Link to="/machines/$id" params={{ id: machine.id }} className={trouble ? 'offline' : ''}>
        <RingWithDot value={!trouble && live.cpu ? live.cpu.usage : null} alert={online ? worst(alerts)?.severity : undefined} />
        <span className="words">
          <span className="line">
            <span className="title">{clean(machine.name)}</span>
            {status ? (
              <span className="quiet sign">
                <SystemSign system={status.system} />
              </span>
            ) : null}
          </span>
          <span className="second">
            {trouble
              ? TROUBLE[trouble].short + seen
              : [
                  live.memory && `Memory ${share(percent(live.memory.used, live.memory.total))}`,
                  disk && `disk ${share(disk.percent)}`,
                ]
                  .filter(Boolean)
                  .join(', ')}
          </span>
        </span>
      </Link>
    </li>
  );
}

function Bell({ machines }: { machines: Machine[] }) {
  const { count, critical } = useFiringMachines(machines);
  const many = count === 1 ? '1 machine' : `${count} machines`;
  return (
    <Link to="/alerts" className="icon-button bell" aria-label={count ? `Alerts: ${many} with an alert` : 'Alerts of all machines'}>
      <Icon name="bell" />
      {count ? (
        <b className={critical ? 'count critical' : 'count'} aria-hidden="true">
          {count}
        </b>
      ) : null}
    </Link>
  );
}

export function Shell() {
  const { machines } = useApp();
  const { isOldLink } = useContext(ShellContext);
  const { id } = useParams({ strict: false });
  const [search, setSearch] = useState('');
  const [isFinding, setFinding] = useState(false);
  const [isListOpen, setListOpen] = useState(false);
  const find = useRef<HTMLInputElement>(null);
  // With one machine there is nothing to find or to switch to.
  const isMany = machines.length > 1;
  const isMachine = id !== undefined;
  const wanted = search.trim().toLowerCase();

  useEffect(() => {
    setListOpen(false);
    setSearch('');
    setFinding(false);
  }, [id]);

  function openFind() {
    setFinding(true);
    // Where the list of machines is closed, what is found has to be seen.
    if (isMachine && matchMedia('(max-width: 899px)').matches) setListOpen(true);
    // After the field is shown.
    requestAnimationFrame(() => find.current?.focus());
  }

  useEffect(() => {
    if (!isMany) return;
    const key = (event: KeyboardEvent) => {
      if (event.key === '/' && !(event.target as Element).closest('input')) {
        event.preventDefault();
        openFind();
      }
      if (event.key === 'Escape') setListOpen(false);
    };
    const away = (event: Event) => {
      if (!(event.target as Element).closest('#side, .switch, .find, .find-open')) setListOpen(false);
    };
    addEventListener('keydown', key);
    addEventListener('pointerdown', away);
    return () => {
      removeEventListener('keydown', key);
      removeEventListener('pointerdown', away);
    };
  });

  return (
    <ShellContext value={{ search: wanted, isListOpen, openList: () => setListOpen((open) => !open), isOldLink }}>
      <div className={`app ${isFinding ? 'finding' : ''} ${isListOpen ? 'list-open' : ''}`}>
        <header className="top">
          <Link to="/" className="brand">
            <LogoMark size={22} />
            <span>Pocketop</span>
          </Link>
          {isMany ? (
            <label className="field find">
              <Icon name="search" size={16} />
              <input
                ref={find}
                type="search"
                placeholder="Find a machine"
                aria-label="Find a machine"
                autoComplete="off"
                spellCheck={false}
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                onBlur={() => !search && setFinding(false)}
                onKeyDown={(event) => {
                  if (event.key !== 'Escape') return;
                  setSearch('');
                  setFinding(false);
                  event.currentTarget.blur();
                }}
              />
              <kbd aria-hidden="true">/</kbd>
            </label>
          ) : null}
          <span className="spacer" />
          {isMany ? (
            <button className="icon-button find-open" aria-label="Find a machine" onClick={openFind}>
              <Icon name="search" />
            </button>
          ) : null}
          <Link to="/add" className="button add" aria-label="Add a machine">
            <Icon name="add" size={18} />
            <span>Add a machine</span>
          </Link>
          <Bell machines={machines} />
          <button className="icon-button" popoverTarget="menu" aria-label="Settings">
            <Icon name="settings" />
          </button>
          <div id="menu" popover="auto" className="menu">
            <button onClick={() => void session.signOut()}>Sign out</button>
            <a href="/licenses.txt" target="_blank" rel="noreferrer">
              Licences
              <span>Simple Icons, Lucide, Geist</span>
            </a>
          </div>
        </header>
        <div className="shell">
          {isMachine ? (
            <nav id="side" className="side" aria-label="Machines">
              <Link to="/" className="all">
                <Icon name="back" size={18} />
                <span>All machines</span>
              </Link>
              <ul>
                {machines.map((machine) => (
                  <SideItem key={machine.id} machine={machine} hidden={!machine.name.toLowerCase().includes(wanted)} />
                ))}
              </ul>
            </nav>
          ) : null}
          <main>
            <Outlet />
          </main>
        </div>
        <ConfirmHost />
        <Toasts first={isOldLink ? 'That link was already used or is too old. You are still signed in.' : null} />
      </div>
    </ShellContext>
  );
}

export function ListPage() {
  const { machines } = useApp();
  const { search } = useContext(ShellContext);
  return <List machines={machines} search={search} />;
}
