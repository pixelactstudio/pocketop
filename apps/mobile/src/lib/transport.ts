import { splitHost } from './link.ts';

/** The native module, as far as this app logic uses it. The app gives every connection a number. */
export type NativeLink = {
  open(
    id: number,
    host: string,
    port: number,
    fingerprint: string,
    /** Name of the key in the Keystore. */
    key: string,
    device: string | null,
    code: string | null,
  ): void;
  send(id: number, text: string): boolean;
  /** Has to follow each message. The module holds back more of them until then. */
  handled(id: number): void;
  /** No events come for this number afterwards. */
  close(id: number): void;
  addListener(name: 'onMessage', listener: (event: { id: number; text: string }) => void): unknown;
  addListener(name: 'onClosed', listener: (event: { id: number; reason: string }) => void): unknown;
};

export type Target = {
  /** `host:port` */
  host: string;
  fingerprint: string;
  key: string;
} & ({ device: string; code?: never } | { code: string; device?: never });

export type Listener = {
  message(text: string): void;
  /**
   * `certificate`, `version`, `protocol`, `key` or `network`. Comes once, and not after `close`.
   */
  closed(reason: string): void;
};

export type Socket = { send(text: string): void; close(): void };

export type Transport = (target: Target, listener: Listener) => Socket;

export function createTransport(native: NativeLink): Transport {
  const listeners = new Map<number, Listener>();
  let last = 0;

  const closed = (id: number, reason: string) => {
    const listener = listeners.get(id);
    listeners.delete(id);
    listener?.closed(reason);
  };
  native.addListener('onMessage', ({ id, text }) => {
    try {
      listeners.get(id)?.message(text);
    } finally {
      native.handled(id);
    }
  });
  native.addListener('onClosed', ({ id, reason }) => closed(id, reason));

  return (target, listener) => {
    const id = ++last;
    listeners.set(id, listener);
    const address = splitHost(target.host);
    try {
      if (!address) throw new Error('not an address');
      native.open(
        id,
        address.host,
        address.port,
        target.fingerprint,
        target.key,
        target.device ?? null,
        target.code ?? null,
      );
    } catch {
      // Not at once, because the caller does not have the socket yet.
      setTimeout(() => closed(id, 'network'), 0);
    }
    return {
      send: (text) => void native.send(id, text),
      close: () => {
        if (listeners.delete(id)) native.close(id);
      },
    };
  };
}
