import assert from 'node:assert/strict';
import test from 'node:test';

import { createSession, KEY, takeCode } from './session.ts';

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
