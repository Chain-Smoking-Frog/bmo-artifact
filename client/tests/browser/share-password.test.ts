import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Locator, Page, Route } from "playwright-core";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind, ArtifactShare } from "../../shared/types";
import type { Screen } from "./screen";

// A share link with a password (`docs/artifact.md`, 「Where a person reads it」), driven in Chromium at a wide window and
// at a phone's width against a stand-in of the service: the share page asks for the password and reads nothing of the
// document until it is given, says under the field why a try was refused, and once a pass is given reads everything on
// it; the document screen's link password dialog sets the password and takes it off. Skipped where the browser
// playwright-core pins is not on the machine.

const ready = browserReady();

// Bounds and never waits: the dev server builds the host on its first page.
const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 180_000;

const WIDTHS = [
  { name: "a wide window", viewport: { width: 1280, height: 900 }, touch: false },
  { name: "a phone", viewport: { width: 360, height: 780 }, touch: true }
] as const;

type Width = (typeof WIDTHS)[number];

const TOKEN = "Tok3nLocked";
const PASS = "Pa55ForTok3n";
const PASSWORD = "open sesame";

const KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

const DOCUMENT: ArtifactDocument = {
  id: 9,
  kind: "record",
  title: "Guarded record",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: {},
  description: "What the guarded record holds",
  attachmentCount: 1,
  hasPicture: false,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

const ATTACHMENT: ArtifactAttachment = {
  id: 5,
  documentId: DOCUMENT.id,
  kind: "file",
  mediaType: "application/octet-stream",
  name: "notes.bin",
  role: null,
  byteCount: 12,
  createdAt: DOCUMENT.createdAt
};

function linkOf(password: boolean): ArtifactShare {
  return { token: TOKEN, documentId: DOCUMENT.id, url: `https://share.example/${TOKEN}`, createdAt: DOCUMENT.createdAt, expiresAt: null, password };
}

interface Behind {
  // Every path asked of the service, with its query.
  asked: string[];
  // The bodies of the password's settings, in the order they came.
  set: unknown[];
}

interface Standing {
  // Whether the link has a password.
  locked: boolean;
  // How the pass is answered: open, refused as a wrong password, or the link held for the seconds named.
  pass?: "open" | "wrong" | number;
  // Whether a pass is no longer taken, as after the password was changed.
  passStale?: boolean;
  // Whether a live link stands for the document.
  linked?: boolean;
}

// The stand-in behind the relay. A link with a password answers its document's reads on the pass alone and
// `password-required` on its token; any other route is answered 404.
async function standBehind(context: BrowserContext, standing: Standing): Promise<Behind> {
  const behind: Behind = { asked: [], set: [] };
  const json = (route: Route, body: unknown, status = 200, headers: Record<string, string> = {}) =>
    route.fulfill({ status, contentType: "application/json", headers, body: JSON.stringify(body) });
  const refused = (route: Route, status: number, code: string) => json(route, { code, message: code }, status);
  const none = { items: [], more: false };
  let locked = standing.locked;

  await context.route("**/relay/artifact/**", async (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname.replace(/^\/relay\/artifact/, "");

    behind.asked.push(`${path}${url.search}`);

    if (path === "/document-kinds" || path === "/label-values") return json(route, none);
    if (path === "/shares") return json(route, standing.linked === false ? none : { items: [linkOf(locked)], more: false });
    if (path === `/documents/${DOCUMENT.id}`) return json(route, DOCUMENT);
    if (path === `/documents/${DOCUMENT.id}/attachments` || path === `/documents/${DOCUMENT.id}/references`) return json(route, none);
    if (path === `/documents/${DOCUMENT.id}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: "Body text." });

    if (path === `/shares/${TOKEN}/password` && route.request().method() === "PUT") {
      const body = route.request().postDataJSON() as { password: string | null };

      behind.set.push(body);
      locked = body.password !== null;

      return json(route, linkOf(locked));
    }

    if (path === `/shares/${TOKEN}`) return json(route, linkOf(locked));

    if (path === `/shares/${TOKEN}/pass`) {
      if (standing.pass === "wrong") return refused(route, 403, "wrong-password");
      if (typeof standing.pass === "number") return json(route, { code: "too-many-attempts", message: "held" }, 429, { "retry-after": String(standing.pass) });

      return json(route, { pass: PASS, expiresAt: DOCUMENT.createdAt });
    }

    const read = new RegExp(`^/shares/(${TOKEN}|${PASS})(/.*)$`).exec(path);

    if (read === null) return route.fulfill({ status: 404, body: "" });
    if (read[1] === TOKEN && locked) return refused(route, 403, "password-required");
    if (read[1] === PASS && standing.passStale === true) return refused(route, 403, "password-required");

    const rest = read[2];

    if (rest === "/document") return json(route, DOCUMENT);
    if (rest === "/kind") return json(route, KIND);
    if (rest === "/content") return route.fulfill({ status: 200, contentType: "text/markdown", body: "# Guarded record\n\nThe guarded text.\n\nFiled with [its notes](notes.bin)." });
    if (rest === "/attachments") return json(route, { items: [ATTACHMENT], more: false });
    if (rest === "/references") return json(route, none);
    if (rest === "/events") return route.fulfill({ status: 200, contentType: "text/event-stream", body: "" });

    return route.fulfill({ status: 404, body: "" });
  });

  return behind;
}

let screen: Screen;

beforeAll(async () => {
  if (ready) screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

async function onScreen(width: Width, standing: Standing, drive: (page: Page, behind: Behind) => Promise<void>, kept?: string): Promise<void> {
  const context = await screen.browser.newContext({ viewport: width.viewport, hasTouch: width.touch, isMobile: width.touch });

  context.setDefaultTimeout(STEP_MS);
  context.setDefaultNavigationTimeout(STEP_MS);

  try {
    const behind = await standBehind(context, standing);

    if (kept !== undefined) await context.addInitScript(([token, pass]) => sessionStorage.setItem(token, pass), [TOKEN, kept] as const);

    await drive(await context.newPage(), behind);
  } finally {
    await context.close();
  }
}

// The reads of the document the share page made: every share read but the link's own and its pass.
function documentReads(behind: Behind): string[] {
  return behind.asked.filter((one) => one.startsWith("/shares/") && !/^\/shares\/[^/?]+(\?.*)?$/.test(one) && !one.includes("/pass?") && !one.endsWith("/password"));
}

async function passwordForm(page: Page): Promise<Locator> {
  await page.goto(`${screen.origin}/artifact/share/${TOKEN}`);

  const form = page.locator("[data-share-password]");

  await form.locator("input[data-share-password-field]").waitFor();

  return form;
}

async function tryPassword(form: Locator, password: string): Promise<void> {
  await form.locator("input[data-share-password-field]").fill(password);
  await form.locator("[data-share-password-open]").click();
}

// The dialog opened from the document's actions, standing or folded into its menu.
async function openDialog(page: Page): Promise<Locator> {
  await page.goto(`${screen.origin}/artifact/${DOCUMENT.id}`);
  await page.getByText("Body text.").waitFor();

  const standing = page.getByRole("button", { name: words.artifact.action.link_password });

  if ((await standing.count()) > 0) await standing.click();
  else {
    await page.getByRole("button", { name: words.artifact.aria.document_menu }).click();
    await page.getByRole("menuitem", { name: words.artifact.action.link_password }).click();
  }

  const dialog = page.getByRole("dialog");

  await dialog.getByText(words.artifact.title.link_password).first().waitFor();

  return dialog;
}

for (const width of WIDTHS) {
  describe.skipIf(!ready)(`at ${width.name}`, () => {
    test(
      "a link with a password shows the form alone, and the right password opens the document on its pass",
      async () => {
        await onScreen(width, { locked: true, pass: "open" }, async (page, behind) => {
          const form = await passwordForm(page);

          expect(await page.getByText("The guarded text.").count()).toBe(0);
          expect(documentReads(behind)).toEqual([]);
          // The page's head is the bare card, naming nothing of the document.
          await page.waitForFunction((title) => document.title === title, words.artifact.preview.protected_title);
          expect(await page.locator("meta[property='og:description'], meta[property='og:image']").count()).toBe(0);

          // The toggle shows what is typed and hides it again.
          const field = form.locator("input[data-share-password-field]");

          await field.fill(PASSWORD);
          expect(await field.getAttribute("type")).toBe("password");
          await form.getByRole("button", { name: words.artifact.action.show_password }).click();
          expect(await field.getAttribute("type")).toBe("text");
          await form.getByRole("button", { name: words.artifact.action.hide_password }).click();
          expect(await field.getAttribute("type")).toBe("password");

          // The form and its open button stand inside the window.
          const open = await form.locator("[data-share-password-open]").boundingBox();

          expect(open !== null && open.x >= 0 && open.x + open.width <= width.viewport.width).toBe(true);

          await tryPassword(form, PASSWORD);
          await page.getByText("The guarded text.").waitFor();

          expect(behind.asked).toContain(`/shares/${TOKEN}/pass?password=${encodeURIComponent(PASSWORD).replace(/%20/g, "+")}`);
          // Every read of the document named the pass and none the token, the events and the attachment's address
          // among them.
          const reads = documentReads(behind);

          expect(reads.length).toBeGreaterThan(0);
          expect(reads.every((one) => one.startsWith(`/shares/${PASS}/`))).toBe(true);
          expect(reads.some((one) => one.startsWith(`/shares/${PASS}/events`))).toBe(true);

          await page.locator("[data-kept-file]").waitFor();

          const addresses = await page.locator("a[href*='/attachments/']").evaluateAll((links) => links.map((link) => link.getAttribute("href") ?? ""));

          expect(addresses.length).toBeGreaterThan(0);
          expect(addresses.every((address) => address.includes(`/shares/${PASS}/attachments/${ATTACHMENT.id}`))).toBe(true);
          expect(await page.evaluate((token) => sessionStorage.getItem(token), TOKEN)).toBe(PASS);
        });
      },
      DRIVING_MS
    );

    test(
      "a wrong password is said under the field, and a link held after wrong passwords says the wait",
      async () => {
        await onScreen(width, { locked: true, pass: "wrong" }, async (page, behind) => {
          const form = await passwordForm(page);

          await tryPassword(form, "not the one");
          await form.getByText(words.artifact.error.wrong_password).waitFor();

          // The error stands under the field, inside the window.
          const fieldBox = await form.locator("input[data-share-password-field]").boundingBox();
          const errorBox = await form.getByText(words.artifact.error.wrong_password).boundingBox();

          expect(fieldBox !== null && errorBox !== null && errorBox.y >= fieldBox.y + fieldBox.height).toBe(true);
          expect(errorBox !== null && errorBox.x + errorBox.width <= width.viewport.width).toBe(true);
          expect(documentReads(behind)).toEqual([]);
        });

        await onScreen(width, { locked: true, pass: 30 }, async (page) => {
          const form = await passwordForm(page);
          const said = words.artifact.error.too_many_attempts.replace("{wait}", words.artifact.label.wait_seconds.replace("{n}", "30"));

          await tryPassword(form, PASSWORD);
          await form.getByText(said).waitFor();
          expect(await form.locator("[data-share-password-open]").isDisabled()).toBe(true);
        });
      },
      DRIVING_MS
    );

    test(
      "a pass kept by the tab opens the document at once, and one no longer taken is dropped for the form",
      async () => {
        await onScreen(
          width,
          { locked: true, pass: "open" },
          async (page, behind) => {
            await page.goto(`${screen.origin}/artifact/share/${TOKEN}`);
            await page.getByText("The guarded text.").waitFor();
            expect(behind.asked.some((one) => one.includes("/pass?"))).toBe(false);
          },
          PASS
        );

        await onScreen(
          width,
          { locked: true, pass: "open", passStale: true },
          async (page) => {
            await page.goto(`${screen.origin}/artifact/share/${TOKEN}`);
            await page.locator("input[data-share-password-field]").waitFor();
            expect(await page.evaluate((token) => sessionStorage.getItem(token), TOKEN)).toBe(null);
          },
          PASS
        );
      },
      DRIVING_MS
    );

    test(
      "a link with no password opens its document as before",
      async () => {
        await onScreen(width, { locked: false }, async (page, behind) => {
          await page.goto(`${screen.origin}/artifact/share/${TOKEN}`);
          await page.getByText("The guarded text.").waitFor();
          expect(await page.locator("[data-share-password]").count()).toBe(0);
          expect(documentReads(behind).every((one) => one.startsWith(`/shares/${TOKEN}/`))).toBe(true);
        });
      },
      DRIVING_MS
    );

    test(
      "the link password dialog sets the password and takes it off, and closes untouched without asking",
      async () => {
        await onScreen(width, { locked: false }, async (page, behind) => {
          let dialog = await openDialog(page);
          const save = dialog.locator("[data-link-password-save]");
          const guard = dialog.locator("[data-link-password-guarded]");

          // Opened and closed untouched, it closes at once.
          expect(await save.isDisabled()).toBe(true);
          await page.keyboard.press("Escape");
          await dialog.waitFor({ state: "detached" });

          dialog = await openDialog(page);
          await guard.click();
          // Changed, it asks before it closes, and the question answered no leaves it open with the change.
          await page.keyboard.press("Escape");
          await page.locator("[role=dialog]").nth(1).waitFor();
          await page.keyboard.press("Escape");
          await page.locator("[role=dialog]").nth(1).waitFor({ state: "detached" });
          expect(await guard.getAttribute("aria-checked")).toBe("true");
          // Too short a password saves nothing.
          await dialog.locator("input[data-link-password-field]").fill("abc");
          expect(await save.isDisabled()).toBe(true);
          await dialog.locator("input[data-link-password-field]").fill(PASSWORD);
          await save.click();
          await dialog.waitFor({ state: "detached" });
          expect(behind.set).toEqual([{ password: PASSWORD }]);

          // Opened again, the link reads as guarded; the field left empty keeps the password, and the switch turned
          // off takes it off.
          dialog = await openDialog(page);
          await dialog.locator("input[data-link-password-field]").waitFor();
          expect(await guard.getAttribute("aria-checked")).toBe("true");
          expect(await save.isDisabled()).toBe(true);
          await guard.click();
          await save.click();
          await dialog.waitFor({ state: "detached" });
          expect(behind.set).toEqual([{ password: PASSWORD }, { password: null }]);
        });
      },
      DRIVING_MS
    );

    test(
      "with no live link the dialog says to make one in sharing first",
      async () => {
        await onScreen(width, { locked: false, linked: false }, async (page) => {
          const dialog = await openDialog(page);

          await dialog.getByText(words.artifact.status.no_link).waitFor();
          expect(await dialog.locator("[data-link-password-save]").count()).toBe(0);
        });
      },
      DRIVING_MS
    );
  });
}
