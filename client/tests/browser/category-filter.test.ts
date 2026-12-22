import { afterAll, beforeAll, beforeEach, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { Browser, Page, Route } from "playwright-core";
import type { Screen } from "./screen";

// The list's category filter (docs/artifact.md, 「Where a person reads it」 and 「A document's category」), driven in a
// real Chromium at a wide window and a phone's: the list's first filter stands every kind in the catalogue and the
// four standing categories at once, however few documents carry them — the stand-in's label values hold none of them
// — a standing category's choice narrows the list by its label and a kind's by kind, and a row stands a carried
// category as a badge in the pack's word. Skipped where the browser playwright-core pins is not on the machine.

const ready = browserReady();
const RELAY = "/relay/artifact";
// The screens' words, in Korean as the host gives them.
const WORDS = words;
const CATEGORY_WORDS: Record<string, string> = words.artifact.category;
const KIND_WORDS: Record<string, string> = words.artifact.kind;

const WIDE = { width: 1280, height: 900 };
const NOW = Date.now();

const KINDS = [
  { name: "search", description: "", hosted: false, contentsDepth: 2, icon: "travel-explore" },
  { name: "record", description: "", hosted: false, contentsDepth: 2, icon: "description-outline" },
  { name: "learning", description: "", hosted: false, contentsDepth: 3, icon: "menu-book-outline" },
  { name: "import", description: "", hosted: false, contentsDepth: 3, icon: "public" },
  { name: "page", description: "", hosted: true, contentsDepth: 0, icon: "web" }
];

// What the stand-in was asked for on /documents: the narrowing each read carried.
const asked: { kind: string | null; label: string | null }[] = [];

function documentOf(id: number, title: string, category?: string) {
  return {
    id,
    kind: "record",
    title,
    scope: null,
    actorName: "tester",
    owner: null,
    ownerUnit: null,
    labels: category === undefined ? {} : { category },
    description: null,
    attachmentCount: 0,
    hasPicture: false,
    createdAt: NOW - id,
    changedAt: NOW - id
  };
}

function json(route: Route, body: unknown, status = 200): Promise<void> {
  return route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
}

async function answer(route: Route): Promise<void> {
  const url = new URL(route.request().url());
  const path = url.pathname.slice(RELAY.length);

  if (path === "/document-kinds") return json(route, { items: KINDS, more: false });

  if (path === "/documents") {
    asked.push({ kind: url.searchParams.get("kind"), label: url.searchParams.get("label") });

    return json(route, {
      items: [documentOf(3, "Deck review", "presentation"), documentOf(2, "Weekly notes"), documentOf(1, "Mail outage notes")],
      more: false
    });
  }

  // The label values hold none of the standing categories: the filter must stand them whatever the documents carry.
  return json(route, { items: [], more: false });
}

// Waits until what is waited for holds, or the bound passes.
async function until(holds: () => boolean | Promise<boolean>, what: string): Promise<void> {
  const end = Date.now() + 30_000;

  while (!(await holds())) {
    if (Date.now() > end) throw new Error(`${what} did not come by waiting`);

    await page.waitForTimeout(50);
  }
}

let screen: Screen | undefined;
let browser: Browser;
let page: Page;

describe.skipIf(!ready)("the list's category filter", () => {
  beforeAll(async () => {
    screen = await standScreen();
    browser = screen.browser;

    const context = await browser.newContext({ viewport: WIDE });

    await context.addCookies([{ name: "nuxt-color-mode", value: "light", url: screen.origin }]);
    page = await context.newPage();
    await page.route((url) => url.pathname.startsWith(`${RELAY}/`), answer);
  }, 300_000);

  afterAll(async () => {
    await screen?.close();
  }, CLOSING_MS);

  beforeEach(() => {
    asked.length = 0;
  });

  test("at a wide window, the filter stands the kinds and the four categories at once, and a choice narrows by its own dimension", async () => {
    await page.setViewportSize(WIDE);
    await page.goto(`${screen!.origin}/artifact?view=list`, { waitUntil: "load", timeout: 120_000 });
    await page.locator("[data-documents-list] li").first().waitFor({ timeout: 120_000 });

    // The row stands a carried category as a badge in the pack's word.
    const row = (title: string) => page.locator("[data-documents-list] li").filter({ hasText: title });

    expect(await row("Deck review").locator("[data-category]").innerText()).toBe(CATEGORY_WORDS.presentation!);

    const filter = page.locator('[data-filter="kind"]');

    await filter.click();

    // The four stand beside the kinds, whatever the documents carry.
    for (const word of ["report", "presentation", "spreadsheet", "document"]) {
      await page.getByRole("option", { name: CATEGORY_WORDS[word]!, exact: true }).waitFor();
    }
    await page.getByRole("option", { name: KIND_WORDS.record!, exact: true }).waitFor();

    // A standing category's choice narrows the list by its label, and the address holds it.
    await page.getByRole("option", { name: CATEGORY_WORDS.report!, exact: true }).click();
    await until(async () => asked.some((one) => one.label === "category:report"), "the list read under the category");
    expect(asked.at(-1)).toEqual({ kind: null, label: "category:report" });
    expect(page.url()).toContain("category=report");

    // A kind's choice narrows by kind and lets the category's go, as one select holds one choice.
    await filter.click();
    await page.getByRole("option", { name: KIND_WORDS.record!, exact: true }).click();
    await until(async () => asked.some((one) => one.kind === "record" && one.label === null), "the list read under the kind");
    expect(asked.at(-1)).toEqual({ kind: "record", label: null });
    expect(page.url()).toContain("kind=record");
    expect(page.url()).not.toContain("category=");
  }, 180_000);
});
