// The login of this browser: a link's code becomes a token, which stays in `localStorage` until the
// server does not take it any more.

export type Session =
  | { is: 'in'; token: string; oldLink?: boolean }
  /** `link`: used or expired. `server`: the login did not reach Pocketop. */
  | { is: 'out'; why: 'none' | 'link' | 'server' | 'ended' | 'signed-out' }
  | { is: 'checking' };

/** `hosts` is missing for this computer. */
export type Machine = { id: string; name: string; hosts?: string[] };

/** What this login may do on top of looking. See docs/security.md. */
export type Rights = { fresh: boolean; control: boolean };

type Deps = {
  storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
  fetch: typeof fetch;
};

export const KEY = 'pocketop-token';

/**
 * Takes the code of a login link out of the address, so that it stays in no history or bookmark. The
 * link also has `?new=…`, which only makes its address a new one.
 */
export function takeCode(
  location: Pick<Location, 'hash' | 'pathname' | 'search'>,
  history: Pick<History, 'replaceState'>,
): string | null {
  const code = new URLSearchParams(location.hash.slice(1)).get('login');
  if (code !== null) history.replaceState(null, '', location.pathname + location.search.replace(/^\?new=[\w-]*$/, ''));
  return code;
}

export function createSession({ storage, fetch }: Deps) {
  const stored = storage.getItem(KEY);
  let session: Session = stored ? { is: 'in', token: stored } : { is: 'out', why: 'none' };
  const listeners = new Set<() => void>();
  let rights: Rights = { fresh: false, control: false };
  const set = (next: Session) => {
    session = next;
    for (const listener of listeners) listener();
  };

  /** The server does not take this token any more. Another tab may have a newer one by now. */
  function ended(token: string): void {
    if (storage.getItem(KEY) !== token) return;
    storage.removeItem(KEY);
    set({ is: 'out', why: 'ended' });
  }

  return {
    get: () => session,
    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    ended,
    /** As the server said with the latest list of machines. */
    rights: () => rights,

    async login(code: string): Promise<void> {
      if (!storage.getItem(KEY)) set({ is: 'checking' });
      let token: unknown;
      let why: 'link' | 'server' = 'server';
      try {
        const response = await fetch('/api/login', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ code }),
        });
        const body = (await response.json()) as { token?: unknown; error?: unknown };
        if (response.ok) token = body.token;
        else if (body.error === 'code') why = 'link';
      } catch {
        // No answer, or none that is JSON.
      }
      const before = storage.getItem(KEY);
      if (typeof token === 'string') {
        storage.setItem(KEY, token);
        set({ is: 'in', token });
      } else if (before) {
        // A link that does not work must not sign out a browser that is signed in.
        set({ is: 'in', token: before, oldLink: why === 'link' });
      } else {
        set({ is: 'out', why });
      }
    },

    /** This browser forgets the token at once, also when the server cannot be told. */
    async signOut(): Promise<void> {
      const token = storage.getItem(KEY);
      storage.removeItem(KEY);
      set({ is: 'out', why: 'signed-out' });
      if (!token) return;
      await fetch('/api/logout', { method: 'POST', headers: { authorization: `Bearer ${token}` } }).catch(() => {});
    },

    /** Another tab signed in or out. */
    changed(): void {
      const token = storage.getItem(KEY);
      if (token && !(session.is === 'in' && session.token === token)) set({ is: 'in', token });
      else if (!token && session.is === 'in') set({ is: 'out', why: 'ended' });
    },

    /** Null when Pocketop does not answer. */
    async machines(token: string): Promise<Machine[] | null> {
      try {
        const response = await fetch('/api/machines', { headers: { authorization: `Bearer ${token}` } });
        if (response.status === 401) ended(token);
        if (!response.ok) return null;
        const body = (await response.json()) as Rights & { machines: Machine[] };
        rights = { fresh: body.fresh, control: body.control };
        return body.machines;
      } catch {
        return null;
      }
    },
  };
}
