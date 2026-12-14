import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Page, Route } from "playwright-core";
import type { ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// The contents entry of the section being read, marked beside a document's text as it is scrolled
// (`docs/artifact.md`, "Where a person reads it"), on the console's document page and the share page beside the text on a
// wide window, and on the console's page in the drawer on a phone. The share page's drawer opens on a phone from the
// head of its text alone, so no section further down is read with it open. Driven in Chromium against a stand-in of the
// service. Skipped where the browser playwright-core pins is not on the machine.

const ready = browserReady();

// Bounds and never waits: the dev server builds the host on its first page.
const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 240_000;

const WIDE = { name: "a wide window", viewport: { width: 1280, height: 900 }, touch: false };
const PHONE = { name: "a phone", viewport: { width: 360, height: 780 }, touch: true };

const TOKEN = "Tok3nScroll";

const KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

const DOCUMENT: ArtifactDocument = {
  id: 42,
  kind: "record",
  title: "Long report",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: {},
  description: "A long report",
  attachmentCount: 0,
  hasPicture: false,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

// Five sections, each taller than the window.
const BODY = [1, 2, 3, 4, 5].map((n) => `## Section ${n}\n\n${Array.from({ length: 30 }, (_, at) => `Paragraph ${at + 1} of section ${n}.`).join("\n\n")}`).join("\n\n");

async function standBehind(context: BrowserContext): Promise<void> {
  const json = (route: Route, body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  const none = { items: [], more: false };

  await context.route("**/relay/artifact/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");
    const rest = /^\/(?:shares\/[^/]+|documents\/42)(\/.*)?$/.exec(path)?.[1] ?? "";

    if (path === "/document-kinds") return json(route, { items: [KIND], more: false });
    if (path === `/shares/${TOKEN}`) return json(route, { token: TOKEN, documentId: DOCUMENT.id, url: "", createdAt: DOCUMENT.createdAt, expiresAt: null });
    if (path === `/shares/${TOKEN}/document` || path === "/documents/42") return json(route, DOCUMENT);
    if (rest === "/kind") return json(route, KIND);
    if (rest === "/content") return route.fulfill({ status: 200, contentType: "text/markdown", body: BODY });
    if (rest === "/attachments" || rest === "/references" || path === "/label-values" || path === "/shares") return json(route, none);

    return route.fulfill({ status: 404, body: "" });
  });
}

// Scrolls the text's own box to where a section's heading stands `past` pixels above its top.
async function scrollTo(page: Page, section: number, past: number): Promise<void> {
  await page.evaluate(
    ([slug, beyond]) => {
      const heading = document.querySelector(`[data-heading="${slug}"]`)!;
      let box = heading.parentElement!;

      while (!(getComputedStyle(box).overflowY === "auto" && box.scrollHeight > box.clientHeight)) box = box.parentElement!;

      box.scrollTop += heading.getBoundingClientRect().top - box.getBoundingClientRect().top + beyond;
    },
    [`section-${section}`, past] as const
  );
}

// The contents stand beside the text on a wide window; on a phone they stand in the drawer the references open.
async function openContents(page: Page, phone: boolean): Promise<void> {
  if (!phone) return;

  await page.getByRole("button", { name: words.artifact.aria.document_menu }).click();
  await page.getByRole("menuitem", { name: words.artifact.label.references }).click();
  await page.locator("aside nav").waitFor();
}

async function closeContents(page: Page, phone: boolean): Promise<void> {
  if (!phone) return;

  await page.keyboard.press("Escape");
  await page.locator("aside nav").waitFor({ state: "detached" });
}

// One entry alone is marked, the named one, and it is drawn on a ground the others are not.
async function marks(page: Page, phone: boolean, section: number): Promise<void> {
  await openContents(page, phone);
  await page.locator('aside nav button[aria-current="location"]').filter({ hasText: `Section ${section}` }).waitFor();

  const grounds = await page.locator("aside nav button").evaluateAll((buttons) =>
    buttons.map((button) => ({ marked: button.hasAttribute("aria-current"), ground: getComputedStyle(button).backgroundColor }))
  );
  const marked = grounds.filter((one) => one.marked);

  expect(marked.length).toBe(1);
  await page.waitForFunction(() => {
    const buttons = [...document.querySelectorAll("aside nav button")];
    const ground = (button: Element) => getComputedStyle(button).backgroundColor;
    const current = buttons.find((button) => button.hasAttribute("aria-current"))!;

    return buttons.filter((button) => button !== current && !button.matches(":hover")).every((button) => ground(button) !== ground(current));
  });
  await closeContents(page, phone);
}

async function followsTheReading(page: Page, phone: boolean): Promise<void> {
  await page.locator('[data-heading="section-5"]').waitFor();
  await marks(page, phone, 1);

  await scrollTo(page, 3, 200);
  await marks(page, phone, 3);

  await scrollTo(page, 2, 200);
  await marks(page, phone, 2);

  await openContents(page, phone);
  await page.locator("aside nav button").filter({ hasText: "Section 4" }).click();
  if (phone) await page.locator("aside nav").waitFor({ state: "detached" });
  await marks(page, phone, 4);
}

let screen: Screen;

beforeAll(async () => {
  if (ready) screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

describe.skipIf(!ready)("the contents mark the section being read", () => {
  for (const [name, path, width] of [
    ["the console's page", `/artifact/${DOCUMENT.id}`, WIDE],
    ["the console's page", `/artifact/${DOCUMENT.id}`, PHONE],
    ["the share page", `/artifact/share/${TOKEN}`, WIDE]
  ] as const) {
    test(
      `on ${name} at ${width.name}, down, up and at a pressed entry`,
      async () => {
        const context = await screen.browser.newContext({ viewport: width.viewport, hasTouch: width.touch, isMobile: width.touch });

        context.setDefaultTimeout(STEP_MS);
        context.setDefaultNavigationTimeout(STEP_MS);

        try {
          await standBehind(context);

          const page = await context.newPage();

          await page.goto(`${screen.origin}${path}`, { waitUntil: "load" });
          await followsTheReading(page, width.touch);
        } finally {
          await context.close();
        }
      },
      DRIVING_MS
    );
  }
});
