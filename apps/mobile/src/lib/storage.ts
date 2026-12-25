// What this phone keeps, apart from the machines, which are in the secure store. Settings,
// notifications and the last readings are each one text under a name.

export type Storage = {
  read(name: string): string | null;
  /** Replaces the whole text in one step. */
  write(name: string, text: string): void;
  remove(name: string): void;
};

/** `check` makes sure of the form, because an older or newer version of the app may have written it. */
export function load<T>(storage: Storage, name: string, check: (value: unknown) => T): T {
  let value: unknown = null;
  try {
    value = JSON.parse(storage.read(name) ?? 'null');
  } catch {
    // Then it is as if nothing was there.
  }
  return check(value);
}

/** For tests. */
export function inMemory(texts = new Map<string, string>()): Storage {
  return {
    read: (name) => texts.get(name) ?? null,
    write: (name, text) => void texts.set(name, text),
    remove: (name) => void texts.delete(name),
  };
}

/** Something that is kept, and that screens can follow. */
export class Kept<T> {
  #value: T;
  readonly #storage: Storage;
  readonly #name: string;
  readonly #listeners = new Set<() => void>();

  constructor(storage: Storage, name: string, check: (value: unknown) => T) {
    this.#storage = storage;
    this.#name = name;
    this.#value = load(storage, name, check);
  }

  get = (): T => this.#value;

  /** Saves first, so that nothing acts on a value that could be lost. */
  set(value: T): void {
    if (value === this.#value) return;
    this.#storage.write(this.#name, JSON.stringify(value));
    this.#value = value;
    for (const listener of this.#listeners) listener();
  }

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };
}
