import { afterAll, beforeAll, beforeEach, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { chromium } from "playwright-core";

import type { Browser, Page } from "playwright-core";

// The heading passed, followed as a text scrolls (docs/artifact.md, "Where a person reads it"), in a real browser: the
// module built as the bundle ships it, over a text that scrolls in a box of its own beside a box that holds no heading.
// Skipped where the browser build is not on the machine.

function browserReady(): boolean {
  try {
    return existsSync(chromium.executablePath());
  } catch {
    return false;
  }
}

const ready = browserReady();
const built = ready ? await Bun.build({ entrypoints: [new URL("../../app/domain/contents-follow.ts", import.meta.url).pathname], target: "browser" }) : null;
const script = built === null ? "" : await built.outputs[0]!.text();

const filler = (height: number) => `<div style="height:${height}px"></div>`;
const heading = (slug: string) => `<h2 data-heading="${slug}" style="margin:0;height:30px;scroll-margin-top:16px">${slug}</h2>`;

// Three sections, the last too short for its heading to reach the top.
const TEXT = `<!doctype html><html><body style="margin:0">
  <div style="height:50px"></div>
  <div id="paper" style="height:300px;overflow-y:auto">
    ${filler(400)}${heading("section-1")}${filler(1000)}${heading("section-2")}${filler(1000)}${heading("section-3")}${filler(40)}
  </div>
  <div id="side" style="height:100px;overflow-y:auto">${filler(500)}</div>
  <script type="module">${script.replaceAll("</script", "<\\/script")}
    window.passed = [];
    followHeadings((slug) => window.passed.push(slug));</script>
</body></html>`;

let browser: Browser;
let page: Page;

// Scrolls a box and answers what was last told once the frame that reads the scroll has run.
async function scrolled(box: string, top: number): Promise<string | null | undefined> {
  return page.evaluate(
    async ([id, at]) => {
      const element = document.getElementById(id)!;
      const heard = new Promise((resolve) => element.addEventListener("scroll", resolve, { once: true }));

      element.scrollTop = at;
      await heard;
      await new Promise((resolve) => requestAnimationFrame(resolve));

      return (window as unknown as { passed: (string | null)[] }).passed.at(-1);
    },
    [box, top] as const
  );
}

// Where the box stands with a heading brought to where a press on its entry brings it: its scroll margin under the top.
async function entryTop(slug: string): Promise<number> {
  return page.evaluate((mark) => {
    const paper = document.getElementById("paper")!;
    const at = document.querySelector(`[data-heading="${mark}"]`)!.getBoundingClientRect().top;

    return paper.scrollTop + at - paper.getBoundingClientRect().top - 16;
  }, slug);
}

describe.skipIf(!ready)("the heading passed in a scrolling text", () => {
  beforeAll(async () => {
    browser = await chromium.launch();
    page = await browser.newPage();
    page.setDefaultTimeout(5_000);
  }, 60_000);

  afterAll(async () => {
    await browser?.close();
  });

  beforeEach(async () => {
    await page.setContent(TEXT);
    await page.waitForFunction(() => "passed" in window);
  });

  test("follows the headings down and back up, a section still passed with none of them in sight", async () => {
    expect(await scrolled("paper", 100)).toBeNull();
    expect(await scrolled("paper", 900)).toBe("section-1");
    expect(await scrolled("paper", 1900)).toBe("section-2");
    expect(await scrolled("paper", 900)).toBe("section-1");
    expect(await scrolled("paper", 0)).toBeNull();
  }, 30_000);

  test("passes a heading brought to its scroll margin under the top", async () => {
    expect(await scrolled("paper", await entryTop("section-2"))).toBe("section-2");
  }, 30_000);

  test("passes the last heading at the box's end, and a box with no heading changes nothing", async () => {
    expect(await scrolled("paper", 100_000)).toBe("section-3");
    expect(await scrolled("side", 200)).toBe("section-3");
  }, 30_000);
});
