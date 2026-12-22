import { beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { DRIVING_MS, RECORD_KIND, STANDING_MS, STEP_MS, browserReady, documentFixture, json } from "./fixtures";
import { standScreen } from "./screen";

import type { BrowserContext, Page } from "playwright-core";
import type { Screen } from "./screen";

// What stands above a document on its screen (`docs/artifact.md`, "Where a person reads it"): opened plainly, the
// screen's bar and row; under a console that frames it in a panel, neither, so the document starts at the frame's
// top. Driven in Chromium at a phone's width against a stand-in of the service. Skipped where the browser
// playwright-core pins is not on the machine.

const ready = browserReady();

const PHONE = { viewport: { width: 360, height: 780 }, hasTouch: true, isMobile: true };

const DOCUMENT = documentFixture({ description: "About the morning report" });

async function standBehind(context: BrowserContext): Promise<void> {
  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");

    if (path === "/document-kinds") return json(route, { items: [RECORD_KIND], more: false });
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
