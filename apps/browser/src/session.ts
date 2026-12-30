// The login of this browser: a token, which stays in `localStorage` until the server does not take
// it any more. It comes from the code of a link, or by itself on a device of the owner.

export type Session =
  | { is: 'in'; token: string; oldLink?: boolean }
  /** `link`: used or expired. `server`: the login did not reach Pocketop. */
  | { is: 'out'; why: 'none' | 'link' | 'server' | 'ended' | 'signed-out' }
  | { is: 'checking' };

/**
 * `hosts` is missing for this computer. `ssh` is where SSH reaches it, such as `me@box:2222`.
 * `joined`: it let this computer in without pairing, because of whose it is.
 */
export type Machine = { id: string; name: string; hosts?: string[]; ssh?: string; joined?: boolean };

/**
 * Whether what this browser may do there is what an account may, and not what its device ID was
 * given: this computer, and a machine over SSH. A command that names the ID makes no sense there.
 */
export const isByAccount = ({ id, hosts, ssh }: Machine, device: string): boolean =>
  id === 'this' || (!!ssh && (!hosts?.length || device === 'ssh'));

/** Whether its section `[people]` says what this browser may do there. */
export const isByPerson = ({ joined }: Machine, device: string): boolean => !!joined && device !== 'ssh';

export const MORE_RIGHTS =
  'It let this computer in without pairing, because it is yours. For more rights, pair it, or name them in the section `[people]` of its config file.';

type Deps = {
  storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
  fetch: typeof fetch;
};

export const KEY = 'pocketop-token';

/**
 * Takes the code of a login link out of the address, so that it stays in no history or bookmark. An
 * address that was printed or opened also has `?new=…`, which only makes it a new one.
 */
export function takeCode(
  location: Pick<Location, 'hash' | 'pathname' | 'search'>,
  history: Pick<History, 'replaceState'>,
): string | null {
  const code = new URLSearchParams(location.hash.slice(1)).get('login');
  const search = location.search.replace(/^\?new=[\w-]*$/, '');
  if (code !== null || search !== location.search) history.replaceState(null, '', location.pathname + search);
  return code;
}

export function createSession({ storage, fetch }: Deps) {
  const stored = storage.getItem(KEY);
  let session: Session = stored ? { is: 'in', token: stored } : { is: 'out', why: 'none' };
  const listeners = new Set<() => void>();
  let owner = false;
  let computer = '';
  /** False after a try without a code, until a token has worked: a server that refuses what it gave must not be asked for ever. */
  let mayTry = true;
  const set = (next: Session) => {
    session = next;
    for (const listener of listeners) listener();
  };

  /** The server does not take this token any more. Another tab may have a newer one by now. */
  function ended(token: string): void {
    if (storage.getItem(KEY) !== token) return;
    storage.removeItem(KEY);
    void enter('ended');
  }

  /** Asks for a token without a code, which only the owner's devices get. `why` is what to say otherwise. */
  async function enter(why: 'none' | 'ended'): Promise<void> {
    if (!mayTry) return set({ is: 'out', why });
    mayTry = false;
    await trade(undefined, why);
  }

  /** Trades the code of a link, or nothing, for a token. */
  async function trade(code: string | undefined, why: 'none' | 'link' | 'ended'): Promise<void> {
    if (!storage.getItem(KEY)) set({ is: 'checking' });
    let token: unknown;
    let problem: typeof why | 'server' = 'server';
    try {
      const response = await fetch('/api/login', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code }),
      });
      const body = (await response.json()) as { token?: unknown; error?: unknown };
      if (response.ok) token = body.token;
      else if (body.error === 'code') problem = why;
    } catch {
      // No answer, or none that is JSON.
    }
    const before = storage.getItem(KEY);
    // Without a code, a login that came meanwhile stays: taking its place would start every tab over.
    if (typeof token === 'string' && (code !== undefined || !before)) {
      storage.setItem(KEY, token);
      set({ is: 'in', token });
    } else if (before) {
      // A link that does not work must not sign out a browser that is signed in.
      set({ is: 'in', token: before, oldLink: problem === 'link' });
    } else {
      set({ is: 'out', why: problem });
    }
  }

  return {
    get: () => session,
    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    ended,
    /** The server knows this device as the owner's, which needs no link. It says so with the list of machines. */
    owner: () => owner,
    /** The name of the computer of this page, which the list can leave out. It comes with the list. */
    computer: () => computer,

    login: (code: string): Promise<void> => trade(code, 'link'),

    /** For a page that is loaded without a code: a device of the owner gets in by itself. */
    async start(): Promise<void> {
      if (!storage.getItem(KEY)) await enter('none');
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
        const body = (await response.json()) as { owner: boolean; computer?: string; machines: Machine[] };
        owner = body.owner === true;
        computer = typeof body.computer === 'string' ? body.computer : '';
        mayTry = true;
        return body.machines;
      } catch {
        return null;
      }
    },
  };
}
