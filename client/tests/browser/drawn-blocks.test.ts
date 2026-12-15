import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import { CLOSING_MS, browserReady, standScreen } from "./screen";

import type { BrowserContext } from "playwright-core";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Screen } from "./screen";

// What a reader at a phone's width sees of a document's drawn blocks (docs/artifact.md, "How a document is drawn"), in
// both schemes: a chart fence drawn as a chart within the column, and a figure fence drawn as its picture with each
// mark's point on the share of the picture it names and its label inside the picture, a tap on a label reaching the
// picture, which opens whole. Driven in Chromium against a stand-in of the service; skipped where the browser
// playwright-core pins is not on the machine.

const ready = browserReady();

// What a test may take at most, a bound and never a wait: the dev server builds the host on its first page.
const STANDING_MS = 300_000;
const STEP_MS = 60_000;
const DRIVING_MS = 240_000;

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };

const KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

const DOCUMENT: ArtifactDocument = {
  id: 43,
  kind: "record",
  title: "Armour report",
  scope: null,
  actorName: "tester",
  owner: null,
  ownerUnit: null,
  labels: {},
  description: "About the armour",
  attachmentCount: 2,
  hasPicture: true,
  createdAt: 1_790_000_000_000,
  changedAt: 1_790_000_000_000
};

const picture = (width: number, height: number) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><rect width="${width}" height="${height}" fill="#8a9a6b"/></svg>`;

// A wide picture, drawn at the column's width, and a tall one, which the height bound draws narrower than the column.
const PICTURES = [
  { id: 1, name: "wide.svg", body: picture(400, 240) },
  { id: 2, name: "tall.svg", body: picture(300, 900) }
];

const ATTACHMENTS: ArtifactAttachment[] = PICTURES.map(({ id, name, body }) => ({
  id,
  documentId: DOCUMENT.id,
  name,
  kind: "image",
  mediaType: "image/svg+xml",
  byteCount: body.length,
  role: null,
  createdAt: DOCUMENT.createdAt
}));

const WIDE_MARKS = [
  { x: 0.2, y: 0.3, label: "Upper front 120 mm" },
  { x: 0.8, y: 0.55, label: "Rear 45 mm" },
  { x: 0.5, y: 0.85, label: "Belly 20 mm" }
];
const TALL_MARKS = [
  { x: 0.3, y: 0.2, label: "Turret 90 mm" },
  { x: 0.7, y: 0.7, label: "Hull 60 mm" }
];

const CHART = {
  title: "Frontal armour is the thickest",
  data: {
    values: [
      { part: "Front", mm: 120 },
      { part: "Side", mm: 80 },
      { part: "Rear", mm: 45 }
    ]
  },
  mark: "bar",
  encoding: { x: { field: "part", type: "nominal", sort: null }, y: { field: "mm", type: "quantitative", title: "Thickness (mm)" } }
};

const fenced = (language: string, written: object) => ["```" + language, JSON.stringify(written), "```"].join("\n");

const BODY = [
  "## Armour",
  fenced("figure", { image: "wide.svg", caption: "Armour by part", marks: WIDE_MARKS }),
  fenced("figure", { image: "tall.svg", caption: "Turret and hull", marks: TALL_MARKS }),
  fenced("chart", CHART)
].join("\n\n");

async function standBehind(context: BrowserContext): Promise<void> {
  const document = `/documents/${DOCUMENT.id}`;
  const none = { items: [], more: false };
  const answers: Record<string, unknown> = {
    "/document-kinds": { items: [KIND], more: false },
    "/label-values": none,
    "/shares": none,
    [document]: DOCUMENT,
    [`${document}/attachments`]: { items: ATTACHMENTS, more: false },
    [`${document}/references`]: none
  };

  await context.route("**/relay/artifact/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/relay\/artifact/, "");
    const kept = PICTURES.find(({ id }) => path === `${document}/attachments/${id}`);

    if (path in answers) return route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(answers[path]) });
    if (path === `${document}/content`) return route.fulfill({ status: 200, contentType: "text/markdown", body: BODY });
    if (kept !== undefined) return route.fulfill({ status: 200, contentType: "image/svg+xml", body: kept.body });
    if (path === `${document}/reads`) return route.fulfill({ status: 204, body: "" });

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

describe.skipIf(!ready)("a document's chart and figure at a phone's width", () => {
  test.each(["dark", "light"])(
    "are drawn in the %s scheme with each point where its figure names it",
    async (scheme) => {
      const context = await screen.browser.newContext(PHONE);

      context.setDefaultTimeout(STEP_MS);
      context.setDefaultNavigationTimeout(STEP_MS);

      try {
        await standBehind(context);
        await context.addCookies([{ name: "nuxt-color-mode", value: scheme, url: screen.origin }]);

        const page = await context.newPage();

        await page.goto(`${screen.origin}/artifact/${DOCUMENT.id}`, { waitUntil: "load" });
        await page.locator(`.markdown-chart[data-drawn="${scheme}"] svg`).first().waitFor();

        // The pictures load as they come near the screen, so each is brought there.
        for (const stage of await page.locator(".markdown-figure-stage").all()) await stage.scrollIntoViewIfNeeded();
        await page.waitForFunction(() => [...document.querySelectorAll<HTMLImageElement>(".markdown-figure img")].every((image) => image.complete && image.naturalWidth > 0));

        const figures = await page.evaluate(() =>
          [...document.querySelectorAll(".markdown-figure-stage")].map((stage) => {
            const drawn = stage.querySelector("img")!.getBoundingClientRect();
            const box = stage.getBoundingClientRect();
            const marks = [...stage.querySelectorAll(".markdown-mark")];
            const labels = marks.map((mark) => mark.firstElementChild!.getBoundingClientRect());

            return {
              width: drawn.width,
              spare: Math.max(Math.abs(box.left - drawn.left), Math.abs(box.right - drawn.right), Math.abs(box.top - drawn.top), Math.abs(box.bottom - drawn.bottom)),
              points: marks.map((mark) => {
                const at = mark.getBoundingClientRect();
                const point = getComputedStyle(mark, "::before");

                return { x: at.left + parseFloat(point.left) - drawn.left, y: at.top + parseFloat(point.top) - drawn.top, width: drawn.width, height: drawn.height };
              }),
              inside: labels.every((label) => label.left >= drawn.left && label.right <= drawn.right),
              apart: labels.every((one, at) => labels.slice(at + 1).every((other) => one.right <= other.left || other.right <= one.left || one.bottom <= other.top || other.bottom <= one.top))
            };
          })
        );

        expect(figures).toHaveLength(2);
        expect(figures[1]!.width).toBeLessThan(figures[0]!.width);

        for (const [index, marks] of [WIDE_MARKS, TALL_MARKS].entries()) {
          const figure = figures[index]!;

          // The stage is the picture's own box, so a share of the one is a share of the other.
          expect(figure.spare).toBeLessThanOrEqual(1);
          expect(figure.inside).toBe(true);
          expect(figure.apart).toBe(true);

          for (const [at, mark] of marks.entries()) {
            const point = figure.points[at]!;

            expect(Math.abs(point.x - mark.x * point.width)).toBeLessThanOrEqual(1.5);
            expect(Math.abs(point.y - mark.y * point.height)).toBeLessThanOrEqual(1.5);
          }
        }

        const chart = await page.locator(".markdown-chart").evaluate((place) => ({
          column: place.getBoundingClientRect().width,
          drawn: place.querySelector("svg")!.getBoundingClientRect().width,
          source: getComputedStyle(place.querySelector(":scope > pre")!).display
        }));

        expect(chart.drawn).toBeLessThanOrEqual(chart.column);
        expect(chart.drawn).toBeGreaterThan(chart.column * 0.8);
        expect(chart.source).toBe("none");
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

        const label = page.locator(".markdown-mark-label").first();

        await label.scrollIntoViewIfNeeded();

        const box = (await label.boundingBox())!;

        await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
        await page.getByRole("dialog").waitFor();
      } finally {
        await context.close();
      }
    },
    DRIVING_MS
  );
});
