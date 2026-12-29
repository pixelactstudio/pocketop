// The login and the list of machines, and with them the pages.
import { RouterProvider } from '@tanstack/react-router';
import { useCallback, useEffect, useState } from 'react';

import { AppContext } from './context.ts';
import { session, tokenNow } from './login.ts';
import { Bare, Message, Welcome } from './pages.tsx';
import { preload, router } from './routes.tsx';
import type { Machine } from './session.ts';
import { ShellContext } from './shell.tsx';
import { connectionOf, useSession } from './use.ts';
import { TROUBLE } from './words.ts';

function SignedIn({ isOldLink }: { isOldLink: boolean }) {
  const [machines, setMachines] = useState<Machine[] | null>(null);
  const [isGone, setGone] = useState(false);

  /** Also brings what this login may do, see `session.rights`. */
  const reload = useCallback(async () => {
    const found = await session.machines(tokenNow());
    if (found) setMachines(found);
    return found;
  }, []);

  useEffect(() => {
    let isOver = false;
    let timer: ReturnType<typeof setTimeout>;
    const load = async () => {
      if ((await reload()) || isOver) return;
      setGone(true);
      timer = setTimeout(load, 3000);
    };
    void load();
    return () => {
      isOver = true;
      clearTimeout(timer);
    };
  }, [reload]);

  // After a restart of `pocketop web`, this login may do less than before.
  useEffect(() => {
    const connection = connectionOf('this');
    let was = connection.getState().status;
    return connection.subscribe(() => {
      const { status } = connection.getState();
      if (status === 'online' && was !== 'online') void reload();
      was = status;
    });
  }, [reload]);

  const isReady = machines !== null;
  useEffect(() => {
    if (!isReady) return;
    const timer = setTimeout(preload, 1000);
    return () => clearTimeout(timer);
  }, [isReady]);

  if (!machines) {
    return <Bare>{isGone ? <Message title={TROUBLE.stopped.title} text={TROUBLE.stopped.help} /> : null}</Bare>;
  }
  return (
    <AppContext value={{ machines, ...session.rights(), reload: async () => void (await reload()) }}>
      <ShellContext value={{ search: '', isListOpen: false, openList: () => {}, isOldLink }}>
        <RouterProvider router={router} />
      </ShellContext>
    </AppContext>
  );
}

export function App() {
  const now = useSession();
  if (now.is === 'checking') return <Welcome why="checking" />;
  if (now.is === 'out') return <Welcome why={now.why} />;
  return <SignedIn key={now.token} isOldLink={now.oldLink ?? false} />;
}
