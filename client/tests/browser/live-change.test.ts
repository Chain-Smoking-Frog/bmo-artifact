import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Route } from "playwright-core";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// What a reader with a document open sees when it is changed while it is read (docs/artifact.md, 「Where a person reads
// it」), in the console and on a share link's page: the screen follows the document's stream, and once the stream tells of a change the text changes where it
// stands with no reload: the paragraph that did not change keeps its element, the one replaced lights up as changed,
// and the one put in comes in at its place as arrived. Driven in Chromium at a phone's width against a stand-in of
// the service, which holds the stream open until the test changes the document. Skipped where the browser
// playwright-core pins is not on the machine.

const ready = browserReady();

// What a test may take at most, a bound and never a wait: the dev server builds the host on its first page.
const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 240_000;

const PHONE = { viewport: { width: 390, height: 844 }, touch: true, isMobile: true };

const KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

const DOCUMENT: ArtifactDocument = {
  id: 42,
  kind: "record",
  title: "Morning report",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: {},
  description: "About the morning report",
  attachmentCount: 0,
  hasPicture: false,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

const BEFORE = "First words.\n\nSecond words.\n\nThird words.";
const AFTER = "First words.\n\nSecond words, changed.\n\nThird words.\n\nFourth words, new.";
// The words an edit puts in to draw a picture, which is attached after them.
const DRAWN = `${AFTER}\n\n![A chart](chart.png)`;

const PICTURE = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAEUlEQVR4nGOQ64nCihiGlgQAVz9BAZb7DCoAAAAASUVORK5CYII=", "base64");

const CHART: ArtifactAttachment = {
  id: 5,
  documentId: 42,
  name: "chart.png",
  kind: "image",
  mediaType: "image/png",
  byteCount: PICTURE.length,
  role: null,
  createdAt: 1_790_000_000_000
};

// What the stand-in holds: the body, the files kept, and the changes the stream tells of, each sent once the test
// settles it.
interface Standing {
  body: string;
  attachments: ArtifactAttachment[];
  told: { kind: string; settled: Promise<void> }[];
}

// The stand-in behind the relay: the document's routes as `standing` holds them, and its stream, which answers each
// time it is opened with the next change once the test settles it, and a short retry so the browser opens it again
// for the next.
async function standBehind(context: BrowserContext, standing: Standing): Promise<void> {
  const json = (route: Route, answer: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(answer) });
  const none = { items: [], more: false };
  let next = 0;

  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");
    const document = `/documents/${DOCUMENT.id}`;

    if (path === "/document-kinds") return json(route, { items: [KIND], more: false });
    if (path === "/label-values" || path === "/shares") return json(route, none);
    if (path === document) return json(route, DOCUMENT);
    if (path === `${document}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: standing.body });
    if (path === `${document}/attachments`) return json(route, { items: standing.attachments, more: false });
    if (path === `${document}/attachments/${CHART.id}`) return route.fulfill({ status: 200, contentType: "image/png", body: PICTURE });
    if (path === `${document}/references`) return json(route, none);
    if (path === `${document}/reads`) return route.fulfill({ status: 204, body: "" });

    if (path === `${document}/events`) {
      const change = standing.told[next];

      if (change === undefined) return route.fulfill({ status: 404, body: "" });

      next += 1;
      await change.settled;

      const id = next;
      const data = JSON.stringify({ id, kind: change.kind, at: DOCUMENT.changedAt, data: DOCUMENT });

      return route.fulfill({
        status: 200,
        contentType: "text/event-stream",
        body: `retry: 50\nid: ${id}\nevent: ${change.kind}\ndata: ${data}\n\n`
      });
    }

    return route.fulfill({ status: 404, body: "" });
  });
}

// A change the test tells of when it calls `tell`.
function toldWhen(kind: string): { change: { kind: string; settled: Promise<void> }; tell: () => void } {
  let tell = (): void => undefined;
  const settled = new Promise<void>((settle) => {
    tell = settle;
  });

  return { change: { kind, settled }, tell };
}

let screen: Screen;

beforeAll(async () => {
  if (ready) screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

describe.skipIf(!ready)("a document changed while it is read", () => {
  test(
    "changes where it stands with no reload: the kept paragraph stays, the replaced one is marked changed, the new one arrived",
    async () => {
      const context = await screen.browser.newContext(PHONE);
      const edited = toldWhen("document.changed");
      const drawn = toldWhen("document.changed");
      const attached = toldWhen("attachment.created");
      const cut = toldWhen("document.changed");
      const standing: Standing = { body: BEFORE, attachments: [], told: [edited.change, drawn.change, attached.change, cut.change] };

      context.setDefaultTimeout(STEP_MS);
      context.setDefaultNavigationTimeout(STEP_MS);

      try {
        await standBehind(context, standing);

        const page = await context.newPage();
        const following = page.waitForRequest((request) => request.url().endsWith(`/documents/${DOCUMENT.id}/events`));

        await page.goto(`${screen.origin}/artifact/${DOCUMENT.id}`, { waitUntil: "load" });

        const text = page.locator(".markdown--finding");
        const paragraph = (words: string) => text.locator("p", { hasText: words });

        await paragraph("Second words.").waitFor();
        await following;

        // A mark on the page and on the first paragraph, which a reload or a drawing whole would take away.
        await page.evaluate(() => {
          (window as unknown as { stayed: boolean }).stayed = true;
          document.querySelector(".markdown--finding p")?.setAttribute("data-kept", "");
        });

        standing.body = AFTER;
        edited.tell();

        await paragraph("Fourth words, new.").waitFor();

        // The words replaced fold away where they stood while their replacement comes in, and then go.
        const replaced = text.locator("[data-text-leaving]");

        expect(await replaced.allInnerTexts()).toEqual(["Second words."]);
        await replaced.waitFor({ state: "detached" });

        expect(await page.evaluate(() => (window as unknown as { stayed?: boolean }).stayed === true)).toBe(true);
        expect(await text.locator("p").allInnerTexts()).toEqual(["First words.", "Second words, changed.", "Third words.", "Fourth words, new."]);
        expect(await paragraph("First words.").getAttribute("data-kept")).toBe("");
        expect(await paragraph("Second words, changed.").getAttribute("data-text-changed")).toBe("");
        expect(await paragraph("Fourth words, new.").getAttribute("data-text-arrived")).toBe("");
        expect(await paragraph("Third words.").getAttribute("data-text-changed")).toBeNull();

        // An edit draws a picture by its name, and the picture is attached after: it comes in where the words put
        // it, drawn from the file once the file is kept, and the paragraphs around it keep their elements.
        standing.body = DRAWN;
        drawn.tell();
        await page.waitForFunction(() => document.querySelector(".markdown--finding")?.lastElementChild?.hasAttribute("data-text-arrived") === true && document.querySelector(".markdown--finding")?.children.length === 5);

        standing.attachments = [CHART];
        attached.tell();

        const picture = text.locator('img[alt="A chart"]');

        await picture.waitFor();
        await page.waitForFunction(() => {
          const image = document.querySelector<HTMLImageElement>('.markdown--finding img[alt="A chart"]');

          return image !== null && image.complete && image.naturalWidth > 0;
        });

        expect(await paragraph("First words.").getAttribute("data-kept")).toBe("");
        expect(await page.evaluate(() => (window as unknown as { stayed?: boolean }).stayed === true)).toBe(true);
        expect(await text.locator("p", { hasText: "words" }).allInnerTexts()).toEqual([
          "First words.",
          "Second words, changed.",
          "Third words.",
          "Fourth words, new."
        ]);

        // A paragraph taken out folds away where it stood, and then goes.
        // The picture drawn again once its file was kept has folded away before.
        const leaving = text.locator("[data-text-leaving]");

        await leaving.waitFor({ state: "detached" });

        standing.body = DRAWN.replace("Third words.\n\n", "");
        cut.tell();

        await leaving.waitFor({ state: "attached" });

        expect(await leaving.allTextContents()).toEqual(["Third words."]);

        await leaving.waitFor({ state: "detached" });

        expect(await text.locator("p", { hasText: "words" }).allInnerTexts()).toEqual([
          "First words.",
          "Second words, changed.",
          "Fourth words, new."
        ]);
        expect(await paragraph("First words.").getAttribute("data-kept")).toBe("");
      } finally {
        await context.close();
      }
    },
    DRIVING_MS
  );
});

// The token of the link the share page is opened at.
const TOKEN = "Tq3mZ8vLx1";

// The stand-in of the share reads of one link: the document as `standing` holds it while the link stands, and the
// link's stream, which tells of each change once the test settles it; once `ended` the link answers as one that has
// ended, its stream among its reads.
async function standShareBehind(context: BrowserContext, standing: Standing & { ended: boolean }): Promise<void> {
  const json = (route: Route, answer: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(answer) });
  const gone = (route: Route) =>
    route.fulfill({ status: 410, contentType: "application/json", body: JSON.stringify({ code: "gone", error: "This share link has ended." }) });
  let next = 0;

  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");
    const link = `/shares/${TOKEN}`;

    if (!path.startsWith(link)) return route.fulfill({ status: 404, body: "" });
    if (standing.ended) return gone(route);
    if (path === `${link}/document`) return json(route, DOCUMENT);
    if (path === `${link}/kind`) return json(route, KIND);
    if (path === `${link}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: standing.body });
    if (path === `${link}/attachments` || path === `${link}/references`) return json(route, { items: [], more: false });

    if (path === `${link}/events`) {
      const change = standing.told[next];

      if (change === undefined) return gone(route);

      next += 1;
      await change.settled;

      const data = JSON.stringify({ id: next, kind: change.kind, at: DOCUMENT.changedAt, data: DOCUMENT });

      return route.fulfill({
        status: 200,
        contentType: "text/event-stream",
        body: `retry: 50\nid: ${next}\nevent: ${change.kind}\ndata: ${data}\n\n`
      });
    }

    return route.fulfill({ status: 404, body: "" });
  });
}

describe.skipIf(!ready)("a shared document changed while its link is open", () => {
  test(
    "changes where it stands with no reload, and says so once the link has ended",
    async () => {
      const context = await screen.browser.newContext(PHONE);
      const edited = toldWhen("document.changed");
      const taken = toldWhen("document.changed");
      const standing = { body: BEFORE, attachments: [], told: [edited.change, taken.change], ended: false };

      context.setDefaultTimeout(STEP_MS);
      context.setDefaultNavigationTimeout(STEP_MS);

      try {
        await standShareBehind(context, standing);

        const page = await context.newPage();
        const following = page.waitForRequest((request) => request.url().endsWith(`/shares/${TOKEN}/events`));

        await page.goto(`${screen.origin}/artifact/share/${TOKEN}`, { waitUntil: "load" });

        const text = page.locator(".markdown--finding");
        const paragraph = (words: string) => text.locator("p", { hasText: words });

        await paragraph("Second words.").waitFor();
        await following;

        await page.evaluate(() => {
          (window as unknown as { stayed: boolean }).stayed = true;
          document.querySelector(".markdown--finding p")?.setAttribute("data-kept", "");
        });

        standing.body = AFTER;
        edited.tell();

        await paragraph("Fourth words, new.").waitFor();
        await text.locator("[data-text-leaving]").waitFor({ state: "detached" });

        expect(await page.evaluate(() => (window as unknown as { stayed?: boolean }).stayed === true)).toBe(true);
        expect(await text.locator("p").allInnerTexts()).toEqual(["First words.", "Second words, changed.", "Third words.", "Fourth words, new."]);
        expect(await paragraph("First words.").getAttribute("data-kept")).toBe("");
        expect(await paragraph("Second words, changed.").getAttribute("data-text-changed")).toBe("");

        // The link is taken away: the change read on it finds it ended, and the page says so in place of the text.
        standing.ended = true;
        taken.tell();

        await page.getByRole("alert").waitFor();

        expect(await text.count()).toBe(0);
        expect(await page.evaluate(() => (window as unknown as { stayed?: boolean }).stayed === true)).toBe(true);
      } finally {
        await context.close();
      }
    },
    DRIVING_MS
  );
});
