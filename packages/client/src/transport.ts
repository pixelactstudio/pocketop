// How `Connection` talks to a machine. The app does it with its native module, a browser page with a
// WebSocket. A transport that has no certificate or key of its own leaves those fields alone.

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
