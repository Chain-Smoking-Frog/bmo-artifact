import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Page, Route } from "playwright-core";
import type { ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// What stands above a document on its screen (`docs/artifact.md`, "Where a person reads it"): opened plainly, the
// screen's bar and row; under a console that frames it in a panel, neither, so the document starts at the frame's
// top. Driven in Chromium at a phone's width against a stand-in of the service. Skipped where the browser
// playwright-core pins is not on the machine.

const ready = browserReady();

// Bounds and never waits: the dev server builds the host on its first page, and a step stays inside the test's own.
const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 120_000;

const PHONE = { viewport: { width: 360, height: 780 }, hasTouch: true, isMobile: true };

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

async function standBehind(context: BrowserContext): Promise<void> {
  const json = (route: Route, body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });

  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");

    if (path === "/document-kinds") return json(route, { items: [KIND], more: false });
    if (path === `/documents/${DOCUMENT.id}`) return json(route, DOCUMENT);
    if (path === `/documents/${DOCUMENT.id}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: "Intro words." });
    if (path === `/documents/${DOCUMENT.id}/attachments` || path === `/documents/${DOCUMENT.id}/references`) return json(route, { items: [], more: false });

    return route.fulfill({ status: 404, body: "" });
  });
}

// What the browser draws around the document: how many bars and rows, and how far down the document starts.
async function drawn(page: Page, address: string): Promise<{ bars: number; rows: number; top: number }> {
  await page.goto(address, { waitUntil: "load" });
  await page.locator(".artifact-masthead").waitFor();
  await page.waitForLoadState("networkidle");

  return {
    bars: await page.getByRole("heading", { name: words.artifact.title.screen, exact: true }).count(),
    rows: await page.locator("[data-document-row]").count(),
    top: (await page.locator(".artifact-paper").boundingBox())!.y
  };
}

let screen: Screen;

beforeAll(async () => {
  if (ready) screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

describe.skipIf(!ready)("a document's screen under a console that frames it", () => {
  test(
    "draws neither a bar nor a row of its own, both of which stand where it is opened plainly",
    async () => {
      const context = await screen.browser.newContext(PHONE);

      context.setDefaultTimeout(STEP_MS);
      context.setDefaultNavigationTimeout(STEP_MS);

      try {
        await standBehind(context);

        const page = await context.newPage();
        const plain = await drawn(page, `${screen.origin}/artifact/${DOCUMENT.id}`);

        expect(plain.bars).toBe(1);
        expect(plain.rows).toBe(1);
        expect(plain.top).toBeGreaterThan(0);
        expect(await drawn(page, `${screen.origin}/artifact/${DOCUMENT.id}?framed`)).toEqual({ bars: 0, rows: 0, top: 0 });
      } finally {
        await context.close();
      }
    },
    DRIVING_MS
  );
});
