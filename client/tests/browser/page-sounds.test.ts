import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { chromium, webkit } from "playwright-core";

import hosting from "../../design/hosted-page.json";
import { HOSTED_PAGE_SANDBOX } from "../../shared/config";

import type { Browser, BrowserType, Frame, Page } from "playwright-core";

// A page's sounds and its questions about the scheme (`docs/artifact.md`, "An HTML page"), checked in a real
// browser where the page stands in a frame sandboxed as the console's is, under the policy every hosted page
// goes out with. The page writes its own band with an `audio` element naming the kept file; the lines ahead
// of it are the design's bridges and bmo-ui's player script, put together as the server puts them, and the
// sound is answered at the address the server hands the page for it.

function browserReady(engine: BrowserType): boolean {
  try {
    return existsSync(engine.executablePath());
  } catch {
    return false;
  }
}

const ready = browserReady(chromium);
// WebKit's build can stand on a machine that lacks the system libraries it starts with.
const webkitRuns =
  browserReady(webkit) &&
  (await webkit.launch().then(
    (started) => started.close().then(() => true),
    () => false
  ));

const bridge = async (name: string): Promise<string> => (await Bun.file(new URL(`../../design/bridges/${name}.js`, import.meta.url)).text()).trimEnd();
const POLICY = [`sandbox ${hosting.sandbox}`, ...hosting.policy].join("; ");
const PLAYER = await Bun.file(new URL("../../node_modules/bmo-ui/dist/bmo-audio-player.js", import.meta.url)).text();
const words = (await Bun.file(new URL("../../i18n/en.json", import.meta.url)).json()) as { artifact: { player: unknown } };

// A second of a tone, as a WAV file: a sound any browser plays with no codec of its own.
function tone(): Buffer {
  const rate = 8000;
  const bytes = Buffer.alloc(44 + rate * 2);
  const ascii = (at: number, text: string) => bytes.write(text, at, "ascii");

  ascii(0, "RIFF");
  bytes.writeUInt32LE(36 + rate * 2, 4);
  ascii(8, "WAVEfmt ");
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(1, 20);
  bytes.writeUInt16LE(1, 22);
  bytes.writeUInt32LE(rate, 24);
  bytes.writeUInt32LE(rate * 2, 28);
  bytes.writeUInt16LE(2, 32);
  bytes.writeUInt16LE(16, 34);
  ascii(36, "data");
  bytes.writeUInt32LE(rate * 2, 40);

  for (let at = 0; at < rate; at += 1) bytes.writeInt16LE(Math.round(Math.sin((at / rate) * 2 * Math.PI * 440) * 12000 * (at / rate)), 44 + at * 2);

  return bytes;
}

const sheet = async (): Promise<string> => (await Bun.file(new URL("../../design/bridges/sound.css", import.meta.url)).text()).trimEnd();

const ORIGIN = "https://archive.test";
const CONSOLE = `${ORIGIN}/console`;
const PAGE_ADDRESS = `${ORIGIN}/api/artifact/documents/7/content`;
const SOUND_ADDRESS = `${ORIGIN}/api/artifact/readings/token/attachments/9`;
const PLAYER_ADDRESS = `${ORIGIN}/api/artifact/player/bmo-audio-player.js`;

// The lines ahead of the page, for a reader in the dark scheme.
const SOUNDS = {
  files: { "narration-ko.ogg": { play: "../../readings/token/attachments/9", download: "../../readings/token/attachments/9?download=true" } },
  words: words.artifact.player,
  locale: "en",
  scheme: "dark"
};
const PRELUDE = [
  `<script data-archive-prelude>${await bridge("scheme")}("dark")</script>`,
  `<script data-archive-prelude defer src="../../player/bmo-audio-player.js"></script>`,
  `<style data-archive-prelude>${await sheet()}</style>`,
  `<script data-archive-prelude>${await bridge("sound")}(${JSON.stringify(SOUNDS)})</script>`
].join("");

// A research page's band under its title, its Mermaid-style question asked as its scripts run, and its
// language switch pausing the sounds it no longer shows.
const PAGE = `<!doctype html>${PRELUDE}<html lang="en"><head><title>Read</title></head><body>
  <h1>Read</h1>
  <section id="band" class="band"><p>Listen while you read</p>
    <audio id="ko" src="attachment:narration-ko.ogg" data-language="ko" controls></audio>
    <audio id="missing" src="attachment:none.ogg" data-language="en"></audio>
  </section>
  <p>Body.</p>
  <script>window.askedDark = matchMedia("(prefers-color-scheme: dark)").matches;</script>
</body></html>`;

const FRAMING = `<iframe id="page" src="${PAGE_ADDRESS}" sandbox="${HOSTED_PAGE_SANDBOX}" style="width:700px;height:500px"></iframe>`;

let browser: Browser;
let page: Page;
const asked: string[] = [];

describe.skipIf(!ready)("a page's sounds and scheme", () => {
  beforeAll(async () => {
    browser = await chromium.launch();
    // The reader's system asks light; the reader's scheme is dark.
    page = await browser.newPage({ viewport: { width: 800, height: 600 }, colorScheme: "light" });
    page.on("request", (request) => asked.push(request.url()));
    page.on("console", (message) => {
      if (message.type() === "error") asked.push(message.text());
    });
    await page.context().route(/^https?:/, (route) => {
      const address = route.request().url().split("?")[0];

      if (address === CONSOLE) return route.fulfill({ contentType: "text/html; charset=utf-8", body: FRAMING });
      if (address === PAGE_ADDRESS) return route.fulfill({ contentType: "text/html; charset=utf-8", headers: { "content-security-policy": POLICY }, body: PAGE });
      if (address === PLAYER_ADDRESS) return route.fulfill({ contentType: "text/javascript", body: PLAYER });
      if (address === SOUND_ADDRESS) return route.fulfill({ contentType: "audio/wav", headers: { "access-control-allow-origin": "*" }, body: tone() });

      return route.abort();
    });
    await page.goto(CONSOLE);
    await page.frameLocator("#page").locator("#ko [data-attachment]").waitFor();
  });

  afterAll(async () => {
    await browser?.close();
  });

  const inPage = <T>(run: () => T): Promise<T> => page.frames().find((frame) => frame.url().startsWith(PAGE_ADDRESS))!.evaluate(run);

  test("stands each audio element in the page's band as the design's player, in its place, its attributes kept", async () => {
    const seen = await inPage(() => {
      const band = document.getElementById("band")!;

      return {
        audios: document.querySelectorAll("audio:not(bmo-audio-player audio)").length,
        children: [...band.children].map((child) => `${child.localName}${child.id === "" ? "" : `#${child.id}`}`),
        language: document.getElementById("ko")!.getAttribute("data-language"),
        src: document.getElementById("ko")!.getAttribute("src"),
        name: document.getElementById("ko")!.shadowRoot!.querySelector("[data-attachment]")!.getAttribute("aria-label"),
        ground: document.getElementById("ko")!.shadowRoot!.querySelector(".audio-element")!.classList.contains("dark")
      };
    });

    expect(seen).toEqual({
      audios: 0,
      children: ["p", "bmo-audio-player#ko", "bmo-audio-player#missing"],
      language: "ko",
      src: "../../readings/token/attachments/9",
      name: "narration-ko.ogg",
      ground: true
    });
  });

  test("plays the kept sound from the address the page was handed, and the page's own script pauses it", async () => {
    await page.frameLocator("#page").locator("#ko button.rounded-full").click();

    const frame = page.frames().find((one) => one.url().startsWith(PAGE_ADDRESS))!;

    await frame.waitForFunction(() => (document.getElementById("ko")!.shadowRoot!.querySelector("audio")!.currentTime ?? 0) > 0.1);
    await frame.evaluate(() => {
      for (const sound of document.querySelectorAll<HTMLElement & { pause: () => void }>("[data-language]")) sound.pause();
    });

    expect(await frame.evaluate(() => document.getElementById("ko")!.shadowRoot!.querySelector("audio")!.paused)).toBe(true);
  });

  test("opens its volume inside the player", async () => {
    await page.frameLocator("#page").locator("#ko [data-volume]").click();

    expect(await inPage(() => document.getElementById("ko")!.shadowRoot!.querySelector("button[aria-label=Mute]") !== null)).toBe(true);
  });

  test("leaves a sound the document keeps no file for saying it cannot be played", async () => {
    await page.frameLocator("#page").locator("#missing").getByText("Cannot be played").waitFor();
  });

  test("never asks for a sound at the address the page wrote, only at the one it was handed", () => {
    expect(asked.filter((one) => one.includes("attachment:narration-ko.ogg") || one.includes("ERR_UNKNOWN_URL_SCHEME"))).toEqual([]);
    expect(asked).toContain(SOUND_ADDRESS);
  });

  test("answers the page's question about the scheme with the reader's, not the system's", async () => {
    expect(await inPage(() => (window as unknown as { askedDark: boolean }).askedDark)).toBe(true);
    expect(await inPage(() => matchMedia("(prefers-color-scheme: light)").matches)).toBe(false);
  });
});

// A page of many sounds, each a screen's part apart, with a button that plays one far down as a page's own
// script does, one in a section the page hides and one the page hides itself.
const MANY = 40;
const addressOfSound = (index: number): string => `${ORIGIN}/api/artifact/readings/token/attachments/${100 + index}`;
const manySounds = {
  ...SOUNDS,
  files: Object.fromEntries(
    Array.from({ length: MANY }, (_, index) => {
      const address = `../../readings/token/attachments/${100 + index}`;

      return [`s-${index}.ogg`, { play: address, download: `${address}?download=true` }];
    })
  )
};
const MANY_PRELUDE = [
  `<script data-archive-prelude defer src="../../player/bmo-audio-player.js"></script>`,
  `<style data-archive-prelude>${await sheet()}</style>`,
  `<script data-archive-prelude>${await bridge("sound")}(${JSON.stringify(manySounds)})</script>`
].join("");
const MANY_PAGE = `<!doctype html>${MANY_PRELUDE}<html lang="en"><head><title>Listen</title></head><body>
  <button id="far" type="button">Play the far one</button>
  <audio id="two"><source src="attachment:s-2.ogg"></audio>
  <script>document.getElementById("two").append(Object.assign(document.createElement("source"), { src: "attachment:s-3.ogg" }));</script>
  ${Array.from({ length: MANY }, (_, index) => `<div style="height:200px"><audio id="s${index}" src="attachment:s-${index}.ogg"></audio></div>`).join("")}
  <audio id="own" src="attachment:s-0.ogg" hidden></audio>
  <div id="folded" style="display:none"><audio id="inside" src="attachment:s-1.ogg"></audio></div>
  <script>document.getElementById("far").addEventListener("click", () => document.getElementById("s30").play());</script>
</body></html>`;

interface Opened {
  page: Page;
  frame: Frame;
  asked: string[];
}

// The page in the console's frame, under `policy`, with the player's script answered or left unloadable.
async function open(browser: Browser, body: string, { player = true, policy = POLICY } = {}): Promise<Opened> {
  const opened = await browser.newPage({ viewport: { width: 800, height: 600 } });
  const asked: string[] = [];

  opened.on("request", (request) => asked.push(request.url()));
  await opened.context().route(/^https?:/, (route) => {
    const address = route.request().url().split("?")[0]!;

    if (address === CONSOLE) return route.fulfill({ contentType: "text/html; charset=utf-8", body: FRAMING });
    if (address === PAGE_ADDRESS) return route.fulfill({ contentType: "text/html; charset=utf-8", headers: { "content-security-policy": policy }, body });
    if (address === PLAYER_ADDRESS && player) return route.fulfill({ contentType: "text/javascript", body: PLAYER });
    if (address.includes("/attachments/")) return route.fulfill({ contentType: "audio/wav", headers: { "access-control-allow-origin": "*" }, body: tone() });

    return route.abort();
  });
  await opened.goto(CONSOLE);
  await opened.frameLocator("#page").locator("audio, bmo-audio-player").first().waitFor({ state: "attached" });

  const frame = opened.frames().find((one) => one.url().startsWith(PAGE_ADDRESS))!;

  await frame.waitForLoadState("load");

  return { page: opened, frame, asked };
}

const heard = (frame: Frame, id: string) =>
  frame.waitForFunction((one) => (document.getElementById(one)!.shadowRoot?.querySelector("audio")?.currentTime ?? 0) > 0.1, id);

// Whether a player draws the sound's own waveform rather than a level row.
const drawn = (frame: Frame, id: string) =>
  frame.waitForFunction(
    (one) => new Set([...(document.getElementById(one)!.shadowRoot?.querySelectorAll<HTMLElement>("[role=slider] > span") ?? [])].map((bar) => bar.style.height)).size > 3,
    id
  );

describe.skipIf(!ready)("a page of many sounds", () => {
  let chrome: Browser;
  let many: Opened;

  beforeAll(async () => {
    chrome = await chromium.launch();
    many = await open(chrome, MANY_PAGE);
    await drawn(many.frame, "s0");
  });

  afterAll(async () => {
    await chrome?.close();
  });

  const standing = () => many.frame.evaluate(() => [...document.querySelectorAll("bmo-audio-player")].map((one) => one.id));

  test("stands only the players near the screen, the others holding a player's height and asking for nothing", async () => {
    const stood = await standing();

    expect(stood).toContain("s0");
    expect(stood).not.toContain("s30");
    expect(stood).not.toContain("own");
    expect(stood).not.toContain("inside");
    expect(stood.length).toBeLessThan(MANY / 2);
    expect(many.asked).not.toContain(addressOfSound(30));
    expect(many.asked).not.toContain(addressOfSound(MANY - 1));
    expect(
      await many.frame.evaluate(() => {
        const waiting = getComputedStyle(document.getElementById("s30")!);

        return [waiting.height, waiting.visibility, getComputedStyle(document.getElementById("own")!).display];
      })
    ).toEqual(["48px", "hidden", "none"]);
  });

  test("keeps the first source's address when another is written after it was taken off", async () => {
    expect(await many.frame.evaluate(() => document.getElementById("two")!.getAttribute("src"))).toBe("../../readings/token/attachments/102");
  });

  test("stands a player as it is scrolled near, and one in a section as the page shows it", async () => {
    await many.frame.evaluate(() => document.getElementById("s20")!.scrollIntoView());
    await drawn(many.frame, "s20");
    await many.frame.evaluate(() => {
      document.getElementById("folded")!.style.display = "block";
      document.getElementById("folded")!.scrollIntoView();
    });
    await many.frame.waitForFunction(() => document.getElementById("inside")!.localName === "bmo-audio-player");
  });

  test("stands a far player and plays it when the page's script asks, and its element still pauses it", async () => {
    const far = await open(chrome, MANY_PAGE);

    await far.frame.evaluate(() => Object.assign(window, { held: document.getElementById("s30") }));
    await far.page.frameLocator("#page").locator("#far").click();
    await heard(far.frame, "s30");

    expect(
      await far.frame.evaluate(() => {
        (window as unknown as { held: HTMLAudioElement }).held.pause();

        return document.getElementById("s30")!.shadowRoot!.querySelector("audio")!.paused;
      })
    ).toBe(true);
    await far.page.close();
  });

  test("leaves every element the browser's own at the handed address where the player cannot be loaded", async () => {
    const bare = await open(chrome, MANY_PAGE.replace('<audio id="s2" ', '<audio id="s2" autoplay controls '), { player: false });

    expect(
      await bare.frame.evaluate(() =>
        ["s2", "s30"].map((id) => {
          const one = document.getElementById(id)!;

          return [one.localName, one.getAttribute("src"), one.hasAttribute("controls"), one.hasAttribute("autoplay"), one.hasAttribute("data-archive-waiting")];
        })
      )
    ).toEqual([
      ["audio", "../../readings/token/attachments/102", true, true, false],
      ["audio", "../../readings/token/attachments/130", false, false, false]
    ]);
    await bare.page.close();
  });
});

describe.skipIf(!webkitRuns)("a page of many sounds in WebKit", () => {
  let safari: Browser;

  beforeAll(async () => {
    safari = await webkit.launch();
  });

  afterAll(async () => {
    await safari?.close();
  });

  // WebKit does not match `'self'` in a sandboxed page, so the policy names the public origin beside it.
  test("draws a sound's waveform and plays a far one a press asks for", async () => {
    const opened = await open(safari, MANY_PAGE, { policy: POLICY.replace("connect-src 'self'", `connect-src 'self' ${ORIGIN}`) });

    await drawn(opened.frame, "s0");
    await opened.page.frameLocator("#page").locator("#far").click();
    await heard(opened.frame, "s30");
  });
});
