// The one login of this page. Imported first by `main.tsx`: the code of a link is taken out of the
// address before anything else runs.
import { dropAll, pauseAll, pauseWhenHidden, startAll } from './connections.ts';
import { createSession, takeCode } from './session.ts';

const code = takeCode(location, history);

/** Some browsers allow no storage. The login then lasts until the page is closed. */
function storage() {
  try {
    localStorage.getItem('pocketop-token');
    return localStorage;
  } catch {
    const items = new Map<string, string>();
    return {
      getItem: (key: string) => items.get(key) ?? null,
      setItem: (key: string, value: string) => void items.set(key, value),
      removeItem: (key: string) => void items.delete(key),
    };
  }
}

export const session = createSession({ storage: storage(), fetch: (...args) => fetch(...args) });

export const tokenNow = (): string => {
  const now = session.get();
  return now.is === 'in' ? now.token : '';
};

let token = tokenNow();
// Registered before React, so that no screen keeps a connection of another login.
session.subscribe(() => {
  if (tokenNow() === token) return;
  token = tokenNow();
  dropAll();
});

if (code !== null) void session.login(code);
else void session.start();
// A link that is put into the address bar of an open page changes only the part after `#`.
addEventListener('hashchange', () => {
  const next = takeCode(location, history);
  if (next !== null) void session.login(next);
});
addEventListener('storage', () => session.changed());
pauseWhenHidden(document, pauseAll, startAll);
