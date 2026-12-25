// Holds back what would open by itself while the app is locked, such as the page of a link.

export class Gate {
  readonly #isOpen: () => boolean;
  readonly #waiting = new Map<string, () => void>();

  constructor(isOpen: () => boolean) {
    this.#isOpen = isOpen;
  }

  /** Does it now, or as soon as the gate is open. Of each kind only the last one waits. */
  pass(kind: string, action: () => void): void {
    if (this.#isOpen()) return action();
    this.#waiting.delete(kind);
    this.#waiting.set(kind, action);
  }

  /** Call this when it may be open now. Whatever still waits then happens, in its order. */
  look(): void {
    for (const [kind, action] of [...this.#waiting]) {
      if (!this.#isOpen()) return;
      this.#waiting.delete(kind);
      action();
    }
  }
}
