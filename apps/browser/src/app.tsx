// The frame around the screens: the login, the routes, the top bar and the list at the side.
import { clean } from '@pocketop/client/check.ts';
import { clock, share } from '@pocketop/client/format.ts';
import { fullest, percent } from '@pocketop/client/live.ts';
import { createRootRoute, createRoute, createRouter, Link, Outlet, RouterProvider, useParams } from '@tanstack/react-router';
import { createContext, useContext, useEffect, useRef, useState } from 'react';

import { List } from './list.tsx';
import { session, tokenNow } from './login.ts';
import { MachineScreen } from './machine.tsx';
import { Bare, Broken, Message, Welcome } from './pages.tsx';
import { Icon, LogoMark, RingWithDot, SystemSign } from './parts.tsx';
import type { Machine } from './session.ts';
import { useMachine, useSession, useStatus, useTitle } from './use.ts';
import { TROUBLE, troubleOf, worst } from './words.ts';

const Signed = createContext<{ machines: Machine[]; isOldLink: boolean }>({ machines: [], isOldLink: false });
const Frame = createContext({ search: '', isListOpen: false, openList: () => {} });

const SIDE_NEEDS = { cpu: true, memory: true, disks: true };

function SideItem({ machine, hidden }: { machine: Machine; hidden: boolean }) {
  const { connection, state } = useMachine(machine.id, SIDE_NEEDS);
  const online = state.status === 'online';
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const { live } = state;
  const disk = fullest(live);
  const seen = live.time && trouble !== 'connecting' ? `, seen ${clock(live.time)}` : '';
  return (
    <li hidden={hidden}>
      <Link to="/machines/$id" params={{ id: machine.id }} className={trouble ? 'offline' : ''}>
        <RingWithDot value={!trouble && live.cpu ? live.cpu.usage : null} alert={online ? worst(state.alerts)?.severity : undefined} />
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

function Shell() {
  const { machines, isOldLink } = useContext(Signed);
  const { id } = useParams({ strict: false });
  const [search, setSearch] = useState('');
  const [isFinding, setFinding] = useState(false);
  const [isListOpen, setListOpen] = useState(false);
  const [isNoteShown, setNoteShown] = useState(isOldLink);
  const find = useRef<HTMLInputElement>(null);
  // With one machine there is nothing to find or to switch to.
  const isMany = machines.length > 1;
  const isMachine = id !== undefined;
  const wanted = search.trim().toLowerCase();

  useEffect(() => {
    setListOpen(false);
    setSearch('');
    setFinding(false);
    scrollTo(0, 0);
  }, [id]);

  useEffect(() => {
    if (!isOldLink) return;
    setNoteShown(true);
    const timer = setTimeout(() => setNoteShown(false), 8000);
    return () => clearTimeout(timer);
  }, [isOldLink]);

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
    <Frame value={{ search: wanted, isListOpen, openList: () => setListOpen((open) => !open) }}>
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
        {isNoteShown ? (
          <div className="toast" role="status">
            That link was already used or is too old. You are still signed in.
          </div>
        ) : null}
      </div>
    </Frame>
  );
}

function ListPage() {
  const { machines } = useContext(Signed);
  const { search } = useContext(Frame);
  return <List machines={machines} search={search} />;
}

function NoPage({ title }: { title: string }) {
  useTitle(title);
  return (
    <Message title={title}>
      <Link to="/" className="button">
        All machines
      </Link>
    </Message>
  );
}

function MachinePage() {
  const { machines } = useContext(Signed);
  const { isListOpen, openList } = useContext(Frame);
  const { id } = useParams({ strict: false });
  const machine = machines.find((one) => one.id === id);
  if (!machine) return <NoPage title={TROUBLE.unknown.title} />;
  return (
    <MachineScreen
      key={machine.id}
      machine={machine}
      isListOpen={isListOpen}
      openList={machines.length > 1 ? openList : null}
    />
  );
}

const root = createRootRoute({ component: Shell, notFoundComponent: () => <NoPage title="There is no page here" /> });
const router = createRouter({
  routeTree: root.addChildren([
    createRoute({ getParentRoute: () => root, path: '/', component: ListPage }),
    createRoute({ getParentRoute: () => root, path: '/machines/$id', component: MachinePage }),
  ]),
  defaultErrorComponent: Broken,
});

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}

function SignedIn({ isOldLink }: { isOldLink: boolean }) {
  const [machines, setMachines] = useState<Machine[] | null>(null);
  const [isGone, setGone] = useState(false);

  useEffect(() => {
    let isOver = false;
    let timer: ReturnType<typeof setTimeout>;
    const load = async () => {
      const found = await session.machines(tokenNow());
      if (isOver) return;
      if (found) return setMachines(found);
      setGone(true);
      timer = setTimeout(load, 3000);
    };
    void load();
    return () => {
      isOver = true;
      clearTimeout(timer);
    };
  }, []);

  if (!machines) {
    return <Bare>{isGone ? <Message title={TROUBLE.stopped.title} text={TROUBLE.stopped.help} /> : null}</Bare>;
  }
  return (
    <Signed value={{ machines, isOldLink }}>
      <RouterProvider router={router} />
    </Signed>
  );
}

export function App() {
  const now = useSession();
  if (now.is === 'checking') return <Welcome why="checking" />;
  if (now.is === 'out') return <Welcome why={now.why} />;
  return <SignedIn key={now.token} isOldLink={now.oldLink ?? false} />;
}
