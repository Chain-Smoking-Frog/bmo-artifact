import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { Browser, Page, Route } from "playwright-core";
import type { Screen } from "./screen";

// The front page and the list (docs/artifact.md, 「The front page」 and 「Where a person reads it」) driven in a real
// Chromium: a section for each kind the reader has a document of, the reads kept and listed, the search and a
// section's link turning the screen into the list and the way back to the front page, the way back from a card to the
// place it was left, and a share page keeping its browser's read. The screens stand alone on the host under `host/`,
// and the service's routes are answered by a stand-in here. Skipped where the browser playwright-core pins is not on
// the machine.

const ready = browserReady();
const RELAY = "/relay/artifact";
// The screens' words, in Korean as the host gives them.
const WORDS = words;
const KIND_WORDS: Record<string, string> = words.artifact.kind;

const WIDE = { width: 1280, height: 900 };

// --- The stand-in service ---

const KINDS = [
  { name: "search", description: "", hosted: false, contentsDepth: 2, icon: "travel-explore" },
  { name: "record", description: "", hosted: false, contentsDepth: 2, icon: "description-outline" },
  { name: "learning", description: "", hosted: false, contentsDepth: 3, icon: "menu-book-outline" },
  { name: "import", description: "", hosted: false, contentsDepth: 3, icon: "public" },
  { name: "page", description: "", hosted: true, contentsDepth: 0, icon: "web" }
];

const NOW = Date.now();
const HOUR = 60 * 60 * 1000;

interface Fixture {
  id: number;
  kind: string;
  title: string;
  hasPicture: boolean;
  category?: string;
  hours: number;
}

// Newest first by number. No document is an import, so the import has no section.
const FIXTURES: Fixture[] = [
  { id: 20, kind: "record", title: "Weekly deploy summary", hasPicture: false, hours: 1 },
  { id: 19, kind: "record", title: "Mail outage notes", hasPicture: false, hours: 2 },
  { id: 18, kind: "search", title: "Disk life compared", hasPicture: true, category: "presentation", hours: 3 },
  { id: 17, kind: "page", title: "Patch advisory", hasPicture: false, category: "advisory", hours: 4 },
  { id: 16, kind: "learning", title: "Index basics", hasPicture: false, hours: 5 },
  { id: 15, kind: "search", title: "GPU prices surveyed", hasPicture: false, hours: 6 },
  { id: 14, kind: "record", title: "Node plan", hasPicture: true, category: "plan", hours: 7 },
  { id: 13, kind: "search", title: "Framework migration notes", hasPicture: false, hours: 8 },
  { id: 12, kind: "record", title: "Power measured", hasPicture: false, hours: 9 },
  { id: 11, kind: "search", title: "Voice engines compared", hasPicture: false, hours: 10 },
  { id: 10, kind: "record", title: "Release checklist", hasPicture: false, hours: 11 },
  { id: 9, kind: "search", title: "Messenger options", hasPicture: false, hours: 12 },
  { id: 8, kind: "page", title: "Console manual", hasPicture: false, category: "manual", hours: 13 }
];

function documentOf(fixture: Fixture) {
  const at = NOW - fixture.hours * HOUR;

  return {
    id: fixture.id,
    kind: fixture.kind,
    title: fixture.title,
    scope: null,
    actorName: "tester",
    owner: null,
    ownerUnit: null,
    labels: fixture.category === undefined ? {} : { category: fixture.category },
    description: `What ${fixture.title.toLowerCase()} says before it is opened.`,
    attachmentCount: 0,
    hasPicture: fixture.hasPicture,
    createdAt: at,
    changedAt: at
  };
}

const SHARED_TOKEN = "Tok3nAbc";
// The documents with a live link, which their cards say are public.
const SHARED = [18, 20];
// What the stand-in was asked to keep: each read of a document, and each share read with its visitor.
const reads: number[] = [];
const visitors: string[] = [];

// A cover picture: a one-colour square.
const PICTURE = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg==",
  "base64"
);

function json(route: Route, body: unknown, status = 200): Promise<void> {
  return route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
}

async function answer(route: Route): Promise<void> {
  const url = new URL(route.request().url());
  const method = route.request().method();
  const path = url.pathname.slice(RELAY.length);
  const query = url.searchParams;

  if (path === "/document-kinds") return json(route, { items: KINDS, more: false });

  if (path === "/documents") {
    const kind = query.get("kind");
    const phrase = (query.get("q") ?? "").toLowerCase();
    const limit = Number(query.get("limit") ?? 30);
    const found = FIXTURES.filter(
      (fixture) =>
        (kind === null || fixture.kind === kind) &&
        (query.get("picture") !== "true" || fixture.hasPicture) &&
        (phrase === "" || fixture.title.toLowerCase().includes(phrase))
    );

    return json(route, { items: found.slice(0, limit).map(documentOf), more: found.length > limit });
  }

  if (path === "/document-reads/recent") {
    const opened = [...new Set([...reads].reverse())].slice(0, Number(query.get("limit") ?? 30));

    return json(route, {
      items: opened.map((id, at) => ({ document: documentOf(FIXTURES.find((fixture) => fixture.id === id)!), readAt: NOW - at })),
      more: false
    });
  }

  if (path === "/document-reads") {
    return json(route, { items: [FIXTURES[3]!, FIXTURES[0]!, FIXTURES[6]!].map((fixture, at) => ({ document: documentOf(fixture), reads: 3 - at })), more: false });
  }

  if (path === "/shares") {
    return json(route, { items: SHARED.map((id) => ({ token: `t${id}aaaaaaa`, documentId: id, url: "", createdAt: NOW, expiresAt: null })), more: false });
  }

  if (path === "/label-values") return json(route, { items: [], more: false });

  const one = /^\/documents\/(\d+)(\/.*)?$/.exec(path);

  if (one !== null) {
    const fixture = FIXTURES.find((each) => each.id === Number(one[1]));
    const rest = one[2] ?? "";

    if (fixture === undefined) return json(route, { code: "not-found", message: "there is no such document" }, 404);
    if (rest === "/reads" && method === "POST") {
      reads.push(fixture.id);

      return route.fulfill({ status: 204 });
    }
    if (rest === "/picture") {
      const width = Number(query.get("width"));

      // A square as wide as asked, as the service's copy of a card wider than the step is.
      return width > 0
        ? route.fulfill({ status: 200, contentType: "image/svg+xml", body: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${width}"><rect width="100%" height="100%" fill="#5a8"/></svg>` })
        : route.fulfill({ status: 200, contentType: "image/png", body: PICTURE });
    }
    if (rest === "/content") return route.fulfill({ status: 200, contentType: "text/markdown", body: `# ${fixture.title}\n\nWords of it.` });
    if (rest === "/attachments" || rest === "/references") return json(route, { items: [], more: false });
    if (rest === "") return json(route, documentOf(fixture));
  }

  const shared = /^\/shares\/([\w-]+)(\/.*)?$/.exec(path);

  if (shared !== null && shared[1] === SHARED_TOKEN) {
    const fixture = FIXTURES[0]!;
    const rest = shared[2] ?? "";

    if (rest === "") return json(route, { token: SHARED_TOKEN, documentId: fixture.id, url: "", createdAt: NOW, expiresAt: null });
    if (rest === "/document") {
      const visitor = query.get("visitor");

      if (visitor !== null) visitors.push(visitor);

      return json(route, documentOf(fixture));
    }
    if (rest === "/kind") return json(route, KINDS[1]);
    if (rest === "/content") return route.fulfill({ status: 200, contentType: "text/markdown", body: "# Shared\n\nWords." });
    if (rest === "/attachments" || rest === "/references") return json(route, { items: [], more: false });
  }

  return json(route, { code: "not-found", message: "nothing stands here" }, 404);
}

// --- The screens and the browser ---

let screen: Screen | null = null;
let origin = "";
let browser: Browser;
let page: Page;

async function until(holds: () => boolean | Promise<boolean>, what: string, ms = 15_000): Promise<void> {
  const end = Date.now() + ms;

  while (!(await holds())) {
    if (Date.now() > end) throw new Error(`${what} did not come within ${ms} ms`);

    await Bun.sleep(25);
  }
}

type Box = { x: number; y: number; width: number; height: number };

async function box(selector: string): Promise<Box> {
  const found = await page.locator(selector).first().boundingBox();

  if (found === null) throw new Error(`${selector} stands nowhere`);

  return found;
}

// The front page opened afresh, every part read.
async function openFront(): Promise<void> {
  await page.goto(`${origin}/artifact`, { waitUntil: "load" });
  await page.locator("[data-section]").first().waitFor();
  await page.locator("[data-most-read-item]").first().waitFor();
  await page.locator("[data-newest] [data-card]").first().waitFor();
}

// The cards of a section that stand on the screen, each its box.
async function shownCards(section: string): Promise<Box[]> {
  return page.locator(`[data-section="${section}"] [data-card]`).evaluateAll((cards) =>
    cards
      .filter((card) => getComputedStyle(card).display !== "none")
      .map((card) => {
        const { x, y, width, height } = card.getBoundingClientRect();

        return { x, y, width, height };
      })
  );
}

describe.skipIf(!ready)("the front page in a browser", () => {
  beforeAll(async () => {
    screen = await standScreen();
    origin = screen.origin;
    browser = screen.browser;

    const context = await browser.newContext({ viewport: WIDE });

    await context.addCookies([{ name: "nuxt-color-mode", value: "light", url: origin }]);
    page = await context.newPage();
    await page.route((url) => url.pathname.startsWith(`${RELAY}/`), answer);

    // The first load compiles the screens and may reload once their dependencies are bundled.
    await page.goto(`${origin}/artifact`, { waitUntil: "load", timeout: 120_000 });
    await page.locator("[data-section]").first().waitFor({ timeout: 120_000 });
  }, 300_000);

  afterAll(async () => {
    await screen?.close();
  }, CLOSING_MS);

  describe("at a wide window", () => {
    test("a section stands for each kind the reader has a document of, in the catalogue's order, each one row of cards", async () => {
      await openFront();

      const sections = await page.locator("[data-section]").evaluateAll((found) => found.map((section) => section.getAttribute("data-section")));

      expect(sections).toEqual(["search", "record", "learning", "page"]);

      const search = await shownCards("search");

      expect(search).toHaveLength(4);
      expect(new Set(search.map((card) => Math.round(card.y))).size).toBe(1);
      expect(await shownCards("learning")).toHaveLength(1);
    }, 60_000);

    test("the recently read stand above the most read, the document just opened first", async () => {
      await openFront();
      await page.locator('[data-section="learning"] [data-card-title]').click();
      await page.waitForURL(`${origin}/artifact/16`);
      await until(() => reads.at(-1) === 16, "the document's read");
      await page.locator("[data-back]").click();
      await page.locator("[data-front]").waitFor();
      await until(async () => (await page.locator("[data-recent-read-item]").first().innerText().catch(() => "")) === "Index basics", "the read listed");

      const kinds = await box("[data-kinds]");
      const recent = await box("[data-recent-read-part]");
      const mostRead = await box("[data-most-read-part]");

      expect(recent.y).toBeGreaterThan(kinds.y + kinds.height - 1);
      expect(mostRead.y).toBeGreaterThan(recent.y + recent.height - 1);
      expect(await page.locator("[data-recent-read-part] h2").innerText()).toBe(WORDS.artifact.front.recent_read);
    }, 60_000);

    test("a section's link opens the list of its kind, and the way back brings the front page again", async () => {
      await openFront();
      await page.locator('[data-section="record"] [data-see-all]').click();
      await page.waitForURL((url) => url.searchParams.get("kind") === "record");
      await page.locator("ul li").first().waitFor();

      expect(await page.locator("[data-front]").count()).toBe(0);
      expect(await page.locator("ul li").count()).toBe(FIXTURES.filter((fixture) => fixture.kind === "record").length);

      await page.locator("[data-to-front]").click();
      await page.locator("[data-front]").waitFor();
      expect(new URL(page.url()).search).toBe("");
    }, 60_000);

    test("a phrase typed turns the front page into the list it finds, the field keeping the focus, and cleared brings it back", async () => {
      await openFront();

      const field = page.getByRole("textbox");

      await field.click();
      await field.pressSequentially("compared");
      await page.waitForURL((url) => url.searchParams.get("q") === "compared");
      await page.locator("ul li").first().waitFor();

      expect(await page.locator("[data-front]").count()).toBe(0);
      expect(await page.locator("ul li").count()).toBe(2);
      expect(await field.evaluate((element) => element === document.activeElement)).toBe(true);

      await field.fill("");
      await page.locator("[data-front]").waitFor();
      expect(new URL(page.url()).searchParams.get("q")).toBeNull();
    }, 60_000);

    test("back from a card opened low on the front page, the reader finds it where they left it", async () => {
      await openFront();

      const scroller = page.locator('[data-slot="body"]').filter({ has: page.locator("[data-front]") });

      await page.locator('[data-section="page"]').scrollIntoViewIfNeeded();

      const left = await scroller.evaluate((element) => element.scrollTop);

      expect(left).toBeGreaterThan(0);
      await page.locator('[data-section="page"] [data-card-title]').first().click();
      await page.waitForURL(`${origin}/artifact/17`);
      await page.locator("[data-back]").click();
      await page.locator("[data-front]").waitFor();
      await until(async () => Math.abs((await scroller.evaluate((element) => element.scrollTop)) - left) <= 1, "the place left");
    }, 60_000);

    test("a share page keeps a read for its browser, the same token each time", async () => {
      visitors.length = 0;

      for (const _ of [1, 2]) {
        await page.goto(`${origin}/artifact/share/${SHARED_TOKEN}`, { waitUntil: "load" });
        await until(() => visitors.length === _, "the share page's read");
      }

      expect(visitors[0]).toMatch(/^[\w-]{8,64}$/);
      expect(visitors[1]).toBe(visitors[0]!);
    }, 60_000);
  });
});
