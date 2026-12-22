import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Page, Route } from "playwright-core";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// The listen band of a markdown document a run filed with its narration (`docs/artifact.md`, "How a document is
// drawn"), driven in Chromium against a stand-in of the service: the
// sounds kept as `head` stand under the masthead, ahead of the body, headed by the band's words in the reader's
// language, the words a research page's own band is headed by, and within the screen's width. Skipped where the
// browser playwright-core pins is not on the machine.

const ready = browserReady();

// What a test may take at most, a bound and never a wait: the dev server builds the host on its first page.
const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 180_000;

const WIDE = { width: 1280, height: 900 };

const KINDS: ArtifactKind[] = [{ name: "research", description: "A research", hosted: false, contentsDepth: 2, icon: "description-outline" }];

const NARRATED: ArtifactDocument = {
  id: 4,
  kind: "research",
  title: "Narrated research",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: { category: "report" },
  description: "About narrated research",
  attachmentCount: 2,
  hasPicture: false,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

function sound(id: number, name: string): ArtifactAttachment {
  return { id, documentId: NARRATED.id, name, kind: "audio", mediaType: "audio/ogg", role: "head", byteCount: 2048, createdAt: 1_790_000_000_000 };
}

const SOUNDS = [sound(11, "narration-ko.ogg"), sound(12, "narration-en.ogg")];

// The stand-in behind the relay: the document, its kind, its body and its two narrations. Any other route is
// answered 404, a sound's bytes among them, which leaves the players standing with nothing to play.
async function standBehind(context: BrowserContext): Promise<void> {
  const json = (route: Route, body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  const none = { items: [], more: false };

  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");

    if (path === "/documents") return json(route, { items: [NARRATED], more: false });
    if (path === "/document-kinds") return json(route, { items: KINDS, more: false });
    if (path === "/label-values" || path === "/shares") return json(route, none);
    if (path === `/documents/${NARRATED.id}`) return json(route, NARRATED);
    if (path === `/documents/${NARRATED.id}/attachments`) return json(route, { items: SOUNDS, more: false });
    if (path === `/documents/${NARRATED.id}/references`) return json(route, none);
    if (path === `/documents/${NARRATED.id}/content`) {
      return route.fulfill({ status: 200, contentType: "text/markdown", body: "# Narrated research\n\nThe body opens here." });
    }

    return route.fulfill({ status: 404, body: "" });
  });
}

let screen: Screen;

beforeAll(async () => {
  if (ready) screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

async function onScreen(drive: (page: Page) => Promise<void>): Promise<void> {
  const context = await screen.browser.newContext({ viewport: WIDE });

  context.setDefaultTimeout(STEP_MS);
  context.setDefaultNavigationTimeout(STEP_MS);

  try {
    await standBehind(context);
    await drive(await context.newPage());
  } finally {
    await context.close();
  }
}

describe.skipIf(!ready)("a narrated document's listen band", () => {
  test(
    "a narrated document's sounds stand under its masthead, headed by the band's words and within the screen",
    async () => {
      await onScreen(async (page) => {
        await page.goto(`${screen.origin}/artifact/${NARRATED.id}`);

        const band = page.locator("[data-listen]");

        await band.waitFor();
        await page.waitForLoadState("networkidle");

        expect(await band.count()).toBe(1);
        expect(await band.getAttribute("aria-label")).toBe(words.artifact.label.listen);
        expect(await band.locator(".artifact-eyebrow").innerText()).toBe(words.artifact.label.listen);
        expect(await band.locator("[data-listen-language]").count()).toBe(SOUNDS.length);

        // Under the masthead and ahead of the body's text.
        const order = await page.evaluate(() => {
          const masthead = document.querySelector(".artifact-masthead");
          const listen = document.querySelector("[data-listen]");
          const body = [...document.querySelectorAll("p")].find((one) => one.textContent === "The body opens here.");
          const follows = (first: Element | null | undefined, then: Element | null | undefined) =>
            first != null && then != null && (first.compareDocumentPosition(then) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;

          return { underMasthead: follows(masthead, listen), aheadOfBody: follows(listen, body) };
        });

        expect(order).toEqual({ underMasthead: true, aheadOfBody: true });

        // Within the screen's width, with nothing pushed past its edge.
        const box = await band.boundingBox();

        expect(box).not.toBeNull();
        expect(box!.x).toBeGreaterThanOrEqual(0);
        expect(box!.x + box!.width).toBeLessThanOrEqual(WIDE.width);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(WIDE.width);
      });
    },
    DRIVING_MS
  );
});
