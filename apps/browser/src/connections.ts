// One `Connection` for each machine, over a WebSocket to the server of this page.
import { Connection } from '@pocketop/client/connection.ts';
import type { Transport } from '@pocketop/client/transport.ts';

import { troubleOf } from './words.ts';

/** After this long without a message the server is asked, and after this much longer it is lost. */
export const QUIET_MS = 5_000;
export const LOST_MS = 8_000;

// A browser cannot send a ping, as the app does, so this asks for something small. Its number is
// one that `Connection` never takes, which drops the answer.
const ASK = JSON.stringify({ id: 0, request: { type: 'alerts' } });

function isWelcome(text: string): boolean {
  try {
    return (JSON.parse(text) as { type?: unknown } | null)?.type === 'welcome';
  } catch {
    return false;
  }
}

/** A browser cannot set headers on a WebSocket, so the token is the first message. */
export function socketTransport(
  url: string,
  token: () => string,
  open = (url: string): WebSocket => new WebSocket(url),
): Transport {
  return (_target, listener) => {
    const socket = open(url);
    let isClosed = false;
    let isWelcomed = false;
    let quiet: ReturnType<typeof setTimeout> | undefined;
    // A frozen server keeps its socket open for good, so silence has to be told apart here.
    const listen = () => {
      clearTimeout(quiet);
      quiet = setTimeout(() => {
        socket.send(ASK);
        quiet = setTimeout(() => {
          isClosed = true;
          socket.close();
          listener.closed('network');
        }, LOST_MS);
      }, QUIET_MS);
    };
    socket.onopen = () => socket.send(JSON.stringify({ type: 'hello', token: token() }));
    socket.onmessage = ({ data }) => {
      const text = String(data);
      // Before `welcome`, a call would be taken for the answer to a question of SSH.
      isWelcomed ||= isWelcome(text);
      if (isWelcomed) listen();
      listener.message(text);
    };
    socket.onclose = () => {
      clearTimeout(quiet);
      if (!isClosed) listener.closed('network');
    };
    return {
      send: (text) => socket.send(text),
      close: () => {
        isClosed = true;
        clearTimeout(quiet);
        // Closing a socket that is still opening writes an error to the console.
        if (socket.readyState === 0) socket.onopen = () => socket.close();
        else socket.close();
      },
    };
  };
}

/** A short look at another tab keeps the connection, so that the page does not start over. */
export const HIDDEN_MS = 5_000;

export function pauseWhenHidden(
  page: Pick<Document, 'visibilityState' | 'addEventListener'>,
  stop: () => void,
  start: () => void,
): void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  page.addEventListener('visibilitychange', () => {
    clearTimeout(timer);
    if (page.visibilityState === 'hidden') timer = setTimeout(stop, HIDDEN_MS);
    else start();
  });
}

const connections = new Map<string, Connection>();

/** Told when a machine turns out to be another one of the list. */
export const movedListeners = new Set<(from: string, to: string) => void>();

export function connectionTo(id: string, token: () => string, refused: (token: string) => void): Connection {
  let connection = connections.get(id);
  if (connection) return connection;
  let sent = '';
  const transport = socketTransport(`/api/machines/${encodeURIComponent(id)}/live`, () => (sent = token()));
  // There is no certificate or key here: the page is served by the machine that it connects to.
  connection = new Connection(transport, { hosts: [id], fingerprint: '', key: '', device: '' }, undefined, 'browser');
  const made = connection;
  let moved: string | null = null;
  made.subscribe(() => {
    if (troubleOf(made.state) === 'login') refused(sent);
    // Once, however often the state changes while it says so.
    if (made.state.moved === moved) return;
    moved = made.state.moved;
    if (moved) for (const tell of movedListeners) tell(id, moved);
  });
  connections.set(id, made);
  return made;
}

/** A machine that was removed: its connection ends. */
export function forget(id: string): void {
  connections.get(id)?.stop();
  connections.delete(id);
}

export const startAll = (): void => connections.forEach((connection) => connection.start());
export const stopAll = (): void => connections.forEach((connection) => connection.stop());
/**
 * For a hidden tab. One that waits for an answer stays: the user may be looking the password up, and
 * the server gives up by itself after a few minutes.
 */
export const pauseAll = (): void => connections.forEach((connection) => connection.state.ask || connection.stop());

/** After a change of the login: what was received belongs to the one before. */
export function dropAll(): void {
  stopAll();
  connections.clear();
}
