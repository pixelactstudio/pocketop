import assert from 'node:assert/strict';
import test from 'node:test';

import { createSession, isByAccount, isByPerson, KEY, takeCode } from './session.ts';

function storage(token?: string) {
  const items = new Map<string, string>(token ? [[KEY, token]] : []);
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    removeItem: (key: string) => void items.delete(key),
  };
}

const answers = (status: number, body: object | null) => {
  const calls: { url: string; init?: RequestInit }[] = [];
  const fetch = (async (url: string, init?: RequestInit) => {
    calls.push({ url, init });
    return new Response(body && JSON.stringify(body), { status });
  }) as typeof globalThis.fetch;
  return { fetch, calls };
};

const unreachable = (async () => {
  throw new TypeError('no server');
}) as typeof globalThis.fetch;

test('the code leaves the address at once', () => {
  const replaced: string[] = [];
  const history = { replaceState: (_: unknown, __: string, url?: string | URL | null) => void replaced.push(String(url)) };
  assert.equal(takeCode({ hash: '#login=a-B_1', pathname: '/', search: '' }, history), 'a-B_1');
  takeCode({ hash: '#login=a', pathname: '/', search: '?new=x-_1' }, history);
  takeCode({ hash: '#login=a', pathname: '/logs', search: '?level=error' }, history);
  assert.deepEqual(replaced, ['/', '/', '/logs?level=error']);
  assert.equal(takeCode({ hash: '', pathname: '/machines/this', search: '' }, history), null);
  assert.equal(replaced.length, 3);
  // The owner's address has no code.
  assert.equal(takeCode({ hash: '', pathname: '/', search: '?new=x-_1' }, history), null);
  assert.deepEqual(replaced.slice(3), ['/']);
});

test('a good code gives a token that stays', async () => {
  const store = storage();
  const session = createSession({ storage: store, ...answers(200, { token: 'new' }) });
  await session.login('code');
  assert.deepEqual(session.get(), { is: 'in', token: 'new' });
  assert.equal(store.getItem(KEY), 'new');
});

test('a used link signs in nobody, and signs out nobody', async () => {
  const fresh = createSession({ storage: storage(), ...answers(403, { error: 'code' }) });
  await fresh.login('code');
  assert.deepEqual(fresh.get(), { is: 'out', why: 'link' });

  const store = storage('old');
  const signedIn = createSession({ storage: store, ...answers(403, { error: 'code' }) });
  await signedIn.login('code');
  assert.deepEqual(signedIn.get(), { is: 'in', token: 'old', oldLink: true });
  assert.equal(store.getItem(KEY), 'old');
});

test('a login that does not reach Pocketop keeps what there is', async () => {
  for (const fetch of [unreachable, answers(500, { error: 'state' }).fetch, answers(403, { error: 'origin' }).fetch]) {
    const session = createSession({ storage: storage(), fetch });
    await session.login('code');
    assert.deepEqual(session.get(), { is: 'out', why: 'server' });
  }
});

/** A server that gives a token to whoever asks without a code, and answers the list with `status`. */
function owners(status = 200) {
  const logins: string[] = [];
  const fetch = (async (url: string, init?: RequestInit) => {
    if (url === '/api/login') return Response.json({ token: `token ${logins.push(String(init?.body))}` });
    return Response.json({ owner: true, machines: [] }, { status });
  }) as typeof globalThis.fetch;
  return { fetch, logins };
}

const settled = () => new Promise((resolve) => setImmediate(resolve));

test('a device of the owner gets in by itself', async () => {
  const store = storage();
  const { fetch, logins } = owners();
  const session = createSession({ storage: store, fetch });
  const started = session.start();
  // Nothing about a link shows meanwhile.
  assert.deepEqual(session.get(), { is: 'checking' });
  await started;
  assert.deepEqual(session.get(), { is: 'in', token: 'token 1' });
  assert.deepEqual(logins, ['{}']);
  await session.machines('token 1');
  assert.equal(session.owner(), true);
  // With a token, there is nothing to ask.
  await session.start();
  assert.equal(logins.length, 1);
});

test('who is not the owner is told why, as before', async () => {
  const none = createSession({ storage: storage(), ...answers(403, { error: 'code' }) });
  await none.start();
  assert.deepEqual(none.get(), { is: 'out', why: 'none' });

  const { fetch, calls } = answers(403, { error: 'code' });
  const ended = createSession({ storage: storage('old'), fetch });
  ended.ended('old');
  await settled();
  assert.deepEqual(ended.get(), { is: 'out', why: 'ended' });
  assert.equal(calls.length, 1);

  const away = createSession({ storage: storage(), fetch: unreachable });
  await away.start();
  assert.deepEqual(away.get(), { is: 'out', why: 'server' });
});

test('a token that ended is replaced, and again after one that worked', async () => {
  const session = createSession({ storage: storage('old'), ...owners() });
  session.ended('old');
  await settled();
  await session.machines('token 1');
  session.ended('token 1');
  await settled();
  assert.deepEqual(session.get(), { is: 'in', token: 'token 2' });
});

test('a server that refuses what it gave is not asked for ever', async () => {
  const { fetch, logins } = owners(401);
  const session = createSession({ storage: storage('old'), fetch });
  await session.machines('old');
  await settled();
  await session.machines('token 1');
  await settled();
  assert.deepEqual(session.get(), { is: 'out', why: 'ended' });
  assert.equal(logins.length, 1);
});

test('after Sign out, nothing signs in by itself', async () => {
  const { fetch, logins } = owners();
  const session = createSession({ storage: storage('old'), fetch });
  await session.signOut();
  // What was still on its way is refused now.
  session.ended('old');
  await settled();
  assert.deepEqual(session.get(), { is: 'out', why: 'signed-out' });
  assert.deepEqual(logins, []);
});

test('a login without a code does not take the place of one from a link', async () => {
  const store = storage();
  const session = createSession({ storage: store, ...owners() });
  const started = session.start();
  store.setItem(KEY, 'theirs');
  await started;
  assert.deepEqual(session.get(), { is: 'in', token: 'theirs', oldLink: false });
});

test('401 forgets the token, 500 and no answer keep it', async () => {
  for (const [status, kept] of [[401, null], [500, 'old']] as const) {
    const store = storage('old');
    const session = createSession({ storage: store, ...answers(status, { error: 'x' }) });
    assert.equal(await session.machines('old'), null);
    assert.equal(store.getItem(KEY), kept);
  }
  const store = storage('old');
  assert.equal(await createSession({ storage: store, fetch: unreachable }).machines('old'), null);
  assert.equal(store.getItem(KEY), 'old');
});

test('a refused old token does not remove a newer one', () => {
  const store = storage('new');
  const session = createSession({ storage: store, fetch: unreachable });
  session.ended('old');
  assert.equal(store.getItem(KEY), 'new');
  assert.equal(session.get().is, 'in');
});

test('signing out forgets the token and tells the server', async () => {
  const store = storage('old');
  const { fetch, calls } = answers(204, null);
  const session = createSession({ storage: store, fetch });
  await session.signOut();
  assert.equal(store.getItem(KEY), null);
  assert.deepEqual(session.get(), { is: 'out', why: 'signed-out' });
  assert.equal(calls[0]!.url, '/api/logout');
  assert.deepEqual(calls[0]!.init?.headers, { authorization: 'Bearer old' });
});

test('another tab signs this one in and out', () => {
  const store = storage();
  const session = createSession({ storage: store, fetch: unreachable });
  store.setItem(KEY, 'theirs');
  session.changed();
  assert.deepEqual(session.get(), { is: 'in', token: 'theirs' });
  store.removeItem(KEY);
  session.changed();
  assert.deepEqual(session.get(), { is: 'out', why: 'ended' });
});

test('knows who decides what this browser may do on a machine', () => {
  const both = { id: 'a', name: 'box', hosts: ['box:7677'], ssh: 'me@box' };
  assert.equal(isByAccount({ id: 'this', name: 'here' }, 'this'), true);
  assert.equal(isByAccount({ id: 'a', name: 'box', ssh: 'me@box' }, ''), true);
  // Paired as well: the way that it is reached now decides.
  assert.equal(isByAccount(both, 'ssh'), true);
  assert.equal(isByAccount(both, 'ab12'), false);
  assert.equal(isByPerson({ ...both, joined: true }, 'ab12'), true);
  assert.equal(isByPerson({ ...both, joined: true }, 'ssh'), false);
  assert.equal(isByPerson(both, 'ab12'), false);
});
