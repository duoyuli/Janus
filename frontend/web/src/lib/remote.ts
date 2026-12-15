// What the pages read from the service, as they draw it: on its way, failed, or read (and kept
// when reading it again fails). See docs/architecture/20261126-web.md#live.

import { type Signal, signal } from "@preact/signals";

/** A read from the service: nothing yet, nothing because the read failed, or what came back
 * (with what went wrong reading it again, when the newest read failed: what was read stays). */
export type Loaded<T> = { state: "loading" } | { state: "failed"; error: string } | { state: "ready"; value: T; error?: string };

/** One thing read from the service and kept in a signal. `load` reads it again; only the newest
 * read counts, so an older answer that comes back late is dropped. */
export class Remote<T> {
  readonly current: Signal<Loaded<T>> = signal({ state: "loading" });
  #asked = 0;
  readonly #read: () => Promise<T>;

  constructor(read: () => Promise<T>) {
    this.#read = read;
  }

  /** What was read, while there is something. */
  get value(): T | undefined {
    const now = this.current.value;
    return now.state === "ready" ? now.value : undefined;
  }

  async load(): Promise<void> {
    const n = ++this.#asked;
    try {
      const value = await this.#read();
      if (n === this.#asked) this.current.value = { state: "ready", value };
    } catch (e) {
      if (n !== this.#asked) return;
      const error = e instanceof Error ? e.message : String(e);
      const had = this.current.peek();
      this.current.value = had.state === "ready" ? { state: "ready", value: had.value, error } : { state: "failed", error };
    }
  }
}
