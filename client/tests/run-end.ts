// What the whole test run stands once and takes down after its last file (the preload's `afterAll`), newest first.
// It imports nothing, so a run that stands no screen loads no browser library.

/** What a hook taking a screen or a browser down may take at most, a bound and never a wait: a loaded machine closes slowly. */
export const CLOSING_MS = 60_000;

const closers: (() => Promise<unknown>)[] = [];

export function atRunEnd(close: () => Promise<unknown>): void {
  closers.unshift(close);
}

export async function endRun(): Promise<void> {
  for (const close of closers.splice(0)) await close();
}
