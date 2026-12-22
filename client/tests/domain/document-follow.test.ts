import { afterEach, beforeEach, describe, expect, test } from "bun:test";

import { eventsAddress } from "../../app/domain/artifact";
import { followDocument } from "../../app/domain/document-follow";
import { sharedEventsAddress } from "../../app/domain/shared-document";

import type { Clock } from "../../app/domain/document-follow";

// One document followed while it is read (docs/api.md, "Events"): each change the stream tells of is handed on, a
// stream that ended is opened afresh once the document still reads, and a stream that keeps failing before it ever
// opens is tried again less and less often, up to a minute, never every few seconds for ever. Driven by a stand-in
// event source and a clock the test turns by hand.

class StandIn extends EventTarget {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSED = 2;
  static made: StandIn[] = [];

  readyState = StandIn.CONNECTING;
  onopen: (() => void) | null = null;
  onerror: (() => void) | null = null;

  constructor(readonly url: string) {
    super();
    StandIn.made.push(this);
  }

  opens(): void {
    this.readyState = StandIn.OPEN;
    this.onopen?.();
  }

  fails(): void {
    this.readyState = StandIn.CLOSED;
    this.onerror?.();
  }

  close(): void {
    this.readyState = StandIn.CLOSED;
  }
}

// A clock whose waits stand until the test runs them.
function handClock(): Clock & { waits: number[]; runNext: () => Promise<void> } {
  const pending: { run: () => void; ms: number }[] = [];

  return {
    waits: [],
    later(run, ms) {
      const wait = { run, ms };

      pending.push(wait);
      this.waits.push(ms);

      return wait;
    },
    cancel(handle) {
      pending.splice(pending.indexOf(handle as { run: () => void; ms: number }), 1);
    },
    async runNext() {
      pending.shift()?.run();
      // The reread the wait starts settles before the stream is opened again.
      await Promise.resolve();
      await Promise.resolve();
    }
  };
}

const realSource = globalThis.EventSource;

const NUXT = ["useAppConfig", "useRuntimeConfig"] as const;

beforeEach(() => {
  StandIn.made = [];
  globalThis.EventSource = StandIn as unknown as typeof EventSource;
  // What the console gives a bundle's module: its configuration naming the relay.
  Object.assign(globalThis, {
    useAppConfig: () => ({ bmoUi: { relayBase: "/relay" } }),
    useRuntimeConfig: () => ({ app: { baseURL: "/" } })
  });
});

afterEach(() => {
  globalThis.EventSource = realSource;

  for (const name of NUXT) Reflect.deleteProperty(globalThis, name);
});

describe("a document followed", () => {
  test("hands on each change the stream tells of", () => {
    let told = 0;
    const following = followDocument(eventsAddress(42), { changed: () => (told += 1), reread: async () => true }, handClock());
    const [source] = StandIn.made;

    expect(source!.url).toBe("/relay/artifact/documents/42/events");
    expect(sharedEventsAddress("a b")).toBe("/relay/artifact/shares/a%20b/events");

    source!.dispatchEvent(new MessageEvent("document.changed", { data: "{}" }));
    source!.dispatchEvent(new MessageEvent("attachment.created", { data: "{}" }));

    expect(told).toBe(2);
    following.stop();
  });

  test("a stream that keeps failing before it opens waits longer each time, up to a minute", async () => {
    const clock = handClock();
    const following = followDocument("/relay/artifact/documents/42/events", { changed: () => undefined, reread: async () => true }, clock);

    for (let tries = 0; tries < 7; tries += 1) {
      StandIn.made.at(-1)!.fails();
      await clock.runNext();
    }

    expect(clock.waits).toEqual([3_000, 6_000, 12_000, 24_000, 48_000, 60_000, 60_000]);
    expect(StandIn.made).toHaveLength(8);

    // Once a stream opens, the next end waits the short time again.
    StandIn.made.at(-1)!.opens();
    StandIn.made.at(-1)!.fails();

    expect(clock.waits.at(-1)).toBe(3_000);
    following.stop();
  });

  test("stops once the document no longer reads, and opens nothing after it is stopped", async () => {
    const clock = handClock();
    let reads = false;
    const following = followDocument("/relay/artifact/documents/42/events", { changed: () => undefined, reread: async () => reads }, clock);

    StandIn.made[0]!.fails();
    await clock.runNext();

    expect(StandIn.made).toHaveLength(1);
    expect(clock.waits).toHaveLength(1);

    reads = true;
    following.stop();
    await clock.runNext();

    expect(StandIn.made).toHaveLength(1);
  });

});
