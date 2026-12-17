import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext, Route } from "playwright-core";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// A document's kept files drawn where its body links them (`docs/artifact.md`, "A file in the body"), and an
// office file among them opened from its row in the office engine's page ("Office files"), driven in Chromium at a phone's width against a stand-in of the service: the row's open button leads to
// the file's own screen, which posts the reader's token into its frame, never into an address, keeps a skeleton
// over the frame until the engine's page says it stands, answers that page, and keeps its row of back, name and
// download to one row's height. Skipped where the browser playwright-core pins is not on the machine.

const ready = browserReady();

const STANDING_MS = 300_000;
const STEP_MS = 40_000;
const DRIVING_MS = 240_000;

const PHONE = { viewport: { width: 360, height: 780 }, hasTouch: true, isMobile: true };
const TOKEN = "office-token";

const KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

const DOCUMENT: ArtifactDocument = {
  id: 42,
  kind: "record",
  title: "Quarter plan",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: {},
  description: null,
  attachmentCount: 3,
  hasPicture: false,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

const FILES: ArtifactAttachment[] = [
  { id: 7, documentId: 42, name: "A rather long quarter plan name for the narrow screen.docx", kind: "file", mediaType: "application/octet-stream", byteCount: 2_048, role: null, createdAt: 1_790_000_000_000 },
  { id: 8, documentId: 42, name: "notes.txt", kind: "text", mediaType: "text/plain", byteCount: 12, role: null, createdAt: 1_790_000_000_000 },
  { id: 9, documentId: 42, name: "floor.png", kind: "image", mediaType: "image/png", byteCount: 68, role: null, createdAt: 1_790_000_000_000 }
] as ArtifactAttachment[];

const BODY = `The plan for the quarter:

- [the quarter plan](<${FILES[0]!.name}>) as filed

What was said is in [the notes](notes.txt).

Its rooms are on [the floor plan](floor.png).

The end.
`;

const PIXEL = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

// The engine's page as the stand-in answers it: it says its frame stands, and writes down the screen's answer.
const ENGINE_PAGE = `<!doctype html><html><body><p>editor</p><script>
window.addEventListener("message", (event) => {
  if (JSON.parse(event.data).MessageId === "Host_PostmessageReady") document.title = "heard";
});
parent.postMessage(JSON.stringify({ MessageId: "App_LoadingStatus", Values: { Status: "Frame_Ready" } }), "*");
</script></body></html>`;

// What the engine's page was opened with: its address and the form it was posted.
const posted: { address: string; body: string }[] = [];

async function standBehind(context: BrowserContext, origin: string): Promise<void> {
  const json = (route: Route, body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  const none = { items: [], more: false };

  await context.route("**/relay/artifact/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace(/^\/relay\/artifact/, "");

    if (path === "/document-kinds") return json(route, { items: [KIND], more: false });
    if (path === "/label-values" || path === "/shares") return json(route, none);
    if (path === "/office/formats") return json(route, { edit: ["docx"], view: [] });
    if (path === `/documents/${DOCUMENT.id}`) return json(route, DOCUMENT);
    if (path === `/documents/${DOCUMENT.id}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: BODY });
    if (path === `/documents/${DOCUMENT.id}/attachments`) return json(route, { items: FILES, more: false });
    if (path === `/documents/${DOCUMENT.id}/references`) return json(route, none);
    if (path === `/documents/${DOCUMENT.id}/attachments/8`) return route.fulfill({ status: 200, contentType: "text/plain", body: "Said aloud.\n" });
    if (path === `/documents/${DOCUMENT.id}/attachments/9`) return route.fulfill({ status: 200, contentType: "image/png", body: PIXEL });
    if (path === `/documents/${DOCUMENT.id}/attachments/7/office` && request.method() === "POST") {
      return json(route, { action: `${origin}/relay/artifact/office/editor/browser/x/cool.html?WOPISrc=source`, accessToken: TOKEN, accessTokenTtl: 1_790_000_000_000, editable: true });
    }
    if (path === "/office/editor/browser/x/cool.html") {
      posted.push({ address: request.url(), body: request.postData() ?? "" });

      return route.fulfill({ status: 200, contentType: "text/html", body: ENGINE_PAGE });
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

describe.skipIf(!ready)("an office file opened from its document", () => {
  test(
    "opens from its row into the engine's page posted its token, its row one line high at a phone's width, and goes back",
    async () => {
      const context = await screen.browser.newContext(PHONE);

      context.setDefaultTimeout(STEP_MS);
      context.setDefaultNavigationTimeout(STEP_MS);

      try {
        await standBehind(context, screen.origin);

        const page = await context.newPage();

        await page.goto(`${screen.origin}/artifact/${DOCUMENT.id}`, { waitUntil: "load" });

        // Only the file the engine reads carries the open button.
        const open = page.locator("[data-attachment-office]");

        await open.waitFor();
        expect(await open.count()).toBe(1);
        expect(await open.getAttribute("href")).toBe("/artifact/files/42/7");

        // The file's row keeps its long name, size, open and download on one line inside the phone's width.
        const row = await open.evaluate((button) => {
          const line = button.closest("[data-kept-file-row]") as HTMLElement;
          const buttons = [...line.querySelectorAll("a, button")].map((each) => each.getBoundingClientRect());

          return {
            overflows: line.scrollWidth > line.clientWidth,
            oneLine: buttons.every((box) => Math.abs(box.top - (buttons[0]?.top ?? 0)) < 1),
            right: Math.max(...buttons.map((box) => box.right)),
            width: window.innerWidth
          };
        });

        expect(row.overflows).toBe(false);
        expect(row.oneLine).toBe(true);
        expect(row.right).toBeLessThanOrEqual(row.width);

        // Each card stands where the body links its file: in the list item, and right under each paragraph, with no
        // list of files after the body.
        await page.getByText("Said aloud.").waitFor();

        const stands = await page.evaluate(() => {
          const names = (element: Element | null) => [...(element?.querySelectorAll("[data-kept-file-row] span[title]") ?? [])].map((span) => span.getAttribute("title"));
          const paragraph = (words: string) => [...document.querySelectorAll(".markdown--finding > p")].find((p) => p.textContent?.includes(words));

          return {
            cards: document.querySelectorAll("[data-kept-file]").length,
            item: names(document.querySelector(".markdown--finding li")),
            notes: names(paragraph("What was said")?.nextElementSibling ?? null),
            floor: names(paragraph("Its rooms")?.nextElementSibling ?? null),
            last: document.querySelector("article")?.lastElementChild?.classList.contains("markdown--finding"),
            overflows: document.documentElement.scrollWidth > window.innerWidth
          };
        });

        expect(stands).toEqual({ cards: 3, item: [FILES[0]!.name], notes: ["notes.txt"], floor: ["floor.png"], last: true, overflows: false });

        // A picture's card opens it whole, and the back gesture puts the viewer away.
        await page.locator("[data-attachment-picture]").tap();
        await page.getByRole("dialog").waitFor();
        await page.goBack();
        await page.getByRole("dialog").waitFor({ state: "detached" });

        await open.click();
        await page.waitForURL("**/artifact/files/42/7");

        const frame = page.locator("[data-office-frame]");

        await frame.waitFor();
        await page.frameLocator("[data-office-frame]").locator("p").waitFor();
        await page.waitForFunction(() => document.querySelector("[data-office-frame]") !== null && (document.querySelector("[data-office-frame]") as HTMLIFrameElement).contentDocument?.title === "heard");

        expect(posted).toHaveLength(1);
        expect(posted[0]?.address).not.toContain(TOKEN);
        expect(new URLSearchParams(posted[0]?.body).get("access_token")).toBe(TOKEN);
        expect(new URLSearchParams(posted[0]?.body).get("access_token_ttl")).toBe("1790000000000");

        // The skeleton has given way to the engine's page, which fills the width under the row.
        await page.locator("[data-office-frame] ~ div").waitFor({ state: "detached" });

        const measured = await page.evaluate(() => {
          const row = document.querySelector("[data-office-row]") as HTMLElement;
          const name = document.querySelector("[data-office-name]") as HTMLElement;
          const frame = document.querySelector("[data-office-frame]") as HTMLElement;
          const box = (element: Element) => element.getBoundingClientRect();

          return {
            rowHeight: box(row).height,
            rowOverflows: row.scrollWidth > row.clientWidth,
            nameText: name.textContent?.trim(),
            nameCut: name.scrollWidth > name.clientWidth,
            frameWidth: box(frame).width,
            frameBottom: box(frame).bottom,
            frameTop: box(frame).top,
            rowBottom: box(row).bottom,
            width: window.innerWidth,
            height: window.innerHeight
          };
        });

        expect(measured.rowHeight).toBeLessThanOrEqual(56);
        expect(measured.rowOverflows).toBe(false);
        expect(measured.nameText).toBe(FILES[0]?.name ?? "");
        expect(measured.nameCut).toBe(true);
        expect(measured.frameWidth).toBe(measured.width);
        expect(measured.frameTop).toBeGreaterThanOrEqual(measured.rowBottom);
        expect(measured.frameBottom).toBeLessThanOrEqual(measured.height);
        // The frame takes the room under the row down to the screen's foot, so the engine draws on all of it.
        expect(measured.height - measured.frameBottom).toBeLessThanOrEqual(1);
        expect(measured.frameBottom - measured.frameTop).toBeGreaterThanOrEqual(measured.height - measured.rowBottom - 1);

        const download = page.locator("[data-office-row] a[download]");

        expect(await download.getAttribute("aria-label")).toBeTruthy();
        expect(await download.getAttribute("href")).toBe("/relay/artifact/documents/42/attachments/7?download=true");

        await page.locator("[data-back]").click();
        await page.waitForURL(`**/artifact/${DOCUMENT.id}`);
        await page.locator("[data-attachment-office]").waitFor();
      } finally {
        await context.close();
      }
    },
    DRIVING_MS
  );
});
