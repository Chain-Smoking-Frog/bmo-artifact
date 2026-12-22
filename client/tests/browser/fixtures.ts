import { existsSync } from "node:fs";

import { chromium } from "playwright-core";

import type { BrowserType, Route } from "playwright-core";
import type { ArtifactDocument, ArtifactKind } from "../../shared/types";

// What the browser tests share: whether a browser is here to drive, the bounds they wait under and the stand-in
// service's common answers.

/** Whether the browser this version of playwright pins is on the machine; a test that needs it is skipped where it is not. */
export function browserReady(engine: BrowserType = chromium): boolean {
  try {
    return existsSync(engine.executablePath());
  } catch {
    return false;
  }
}

// Bounds and never waits: the dev server builds the host on its first page.
export const STANDING_MS = 300_000;
export const STEP_MS = 60_000;
export const DRIVING_MS = 240_000;

/** A list holding nothing. */
export const NONE = { items: [], more: false };

export const RECORD_KIND: ArtifactKind = { name: "record", description: "A record", hosted: false, contentsDepth: 2, icon: "description-outline" };

export const PIXEL = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

export function documentFixture(own: Partial<ArtifactDocument> = {}): ArtifactDocument {
  return {
    id: 42,
    kind: "record",
    title: "Morning report",
    scope: null,
    actorName: "tester",
    owner: null,
    ownerUnit: null,
    labels: {},
    description: null,
    attachmentCount: 0,
    hasPicture: false,
    createdAt: 1_790_000_000_000,
    changedAt: 1_790_000_000_000,
    ...own
  };
}

export function json(route: Route, body: unknown, status = 200, headers: Record<string, string> = {}): Promise<void> {
  return route.fulfill({ status, headers, contentType: "application/json", body: JSON.stringify(body) });
}
