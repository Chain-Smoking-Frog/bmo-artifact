// One document followed while it is read (docs/api.md, 「Events」): the service's stream of that document's changes,
// the document's own for a signed-in reader or a share link's for whoever holds the link, through the console's relay, so the screen reads it again whenever it changes and the reader never presses to see
// the newest. The browser resumes the stream after the last change it heard; where the service ends it or refuses to
// resume, the screen reads the document afresh and follows it again, and gives up once the document can no longer
// be read.

/** The kinds a document's stream tells of. */
export const FOLLOWED_KINDS = [
  "document.created",
  "document.changed",
  "document.deleted",
  "attachment.created",
  "attachment.replaced",
  "attachment.deleted"
] as const;

// How long a stream that ended waits before it is opened afresh, and the ceiling that wait doubles to while the
// stream keeps failing before it ever opens.
const REOPEN_MS = 3_000;
const REOPEN_CAP_MS = 60_000;

// How long the screen waits before it opens the stream afresh, after `failures` tries in a row that never opened.
function reopenDelay(failures: number): number {
  return Math.min(REOPEN_MS * 2 ** failures, REOPEN_CAP_MS);
}

/** What the follower waits with: the browser's timers, or a test's own. */
export interface Clock {
  later: (run: () => void, ms: number) => unknown;
  cancel: (handle: unknown) => void;
}

const TIMERS: Clock = {
  later: (run, ms) => setTimeout(run, ms),
  cancel: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>)
};

/** What the screen hands its follower: what to do on a change, and how to read the document afresh. */
export interface Follower {
  /** A change was told of. */
  changed: () => void;
  /** The stream is opened afresh after it ended: read the document again; false where it can no longer be read. */
  reread: () => Promise<boolean>;
}

/** The document whose stream stands at `address` followed until `stop` is called. */
export function followDocument(address: string, follower: Follower, clock: Clock = TIMERS): { stop: () => void } {
  let source: EventSource | null = null;
  let reopening: unknown = null;
  let standing = true;
  // The tries in a row whose stream never opened, which stretch the wait before the next.
  let failures = 0;

  function read(): void {
    follower.changed();
  }

  function open(): void {
    source = new EventSource(address);

    for (const kind of FOLLOWED_KINDS) source.addEventListener(kind, read);

    source.onopen = () => {
      failures = 0;
    };

    source.onerror = () => {
      // The browser reconnects on its own while the stream stands open; once it gives up the screen opens it afresh.
      if (source?.readyState !== EventSource.CLOSED || !standing) return;

      source = null;
      reopening = clock.later(async () => {
        reopening = null;

        if (standing && (await follower.reread()) && standing) open();
      }, reopenDelay(failures));
      failures += 1;
    };
  }

  open();

  return {
    stop(): void {
      standing = false;

      if (reopening !== null) clock.cancel(reopening);

      reopening = null;
      source?.close();
      source = null;
    }
  };
}
