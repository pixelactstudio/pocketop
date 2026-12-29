// What was open, chosen and typed, so that it can be given back after the activity was started anew,
// as for another density. JavaScript lives through that.

/** The open pages, as far as it matters here. */
interface Pages {
  routes: readonly { key?: string; state?: object }[];
}

export class Kept<P extends Pages> {
  #now = new Map<string, unknown>();
  #before = new Map<string, unknown>();
  #pages: { open: P; links: number } | undefined;
  #back: { open: P; links: number } | undefined;

  /** The app was mounted. Only after a restart is anything given back. */
  start(restarted: boolean): void {
    this.#before = restarted ? this.#now : new Map();
    this.#now = new Map();
    if (!restarted) this.#pages = undefined;
    this.#back = this.#pages;
  }

  /** The value from before the restart. Once it was taken over, or without one, the first. */
  value<T>(id: string, first: () => T): T {
    return this.#before.has(id) ? (this.#before.get(id) as T) : first();
  }

  /** An id is the key of its page, a space and a name. */
  keep(id: string, value: unknown): void {
    this.#before.delete(id);
    this.#now.set(id, value);
  }

  forget(id: string): void {
    this.#before.delete(id);
    this.#now.delete(id);
  }

  /** These pages are open now, after so many links. What belonged to a closed one goes. */
  show(pages: P, links: number): void {
    this.#pages = { open: pages, links };
    const open = new Set(keysOf(pages));
    for (const id of this.#now.keys()) if (!open.has(id.slice(0, id.indexOf(' ')))) this.#now.delete(id);
  }

  /** A link came: its page wins over those from before. */
  linked(): void {
    this.#back = this.#pages = undefined;
  }

  /** The pages from before the restart, once, and not if a link came since they were open. */
  takePages(links: number): P | undefined {
    const back = this.#back;
    this.#back = undefined;
    return back && back.links === links ? back.open : undefined;
  }
}

const keysOf = ({ routes }: Pages): string[] =>
  routes.flatMap(({ key, state }) => [key ?? '', ...(state ? keysOf(state as Pages) : [])]);
