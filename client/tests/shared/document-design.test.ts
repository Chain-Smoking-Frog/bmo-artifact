import { describe, expect, test } from "bun:test";

import { DARK_PALETTE, LIGHT_PALETTE } from "../../shared/document-design";

import type { DocumentPalette } from "../../shared/document-design";

// The document palette's own promise: every ink and tone reads at 4.5:1 or better on each surface of
// its scheme, a tone on its own soft tint included. Worked out with the WCAG contrast ratio, since
// every colour is a plain hex value.

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));

  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

function ratio(one: string, other: string): number {
  const [light, dark] = [luminance(one), luminance(other)].sort((a, b) => b - a);

  return (light! + 0.05) / (dark! + 0.05);
}

const INKS = ["ink", "ink-soft", "muted", "accent", "ok", "warn"] as const;
const SURFACES = ["paper", "surface", "sunk"] as const;
const TINTS = [
  ["accent", "accent-soft"],
  ["ok", "ok-soft"],
  ["warn", "warn-soft"],
  ["ink-soft", "sunk"]
] as const;

describe.each([
  ["light", LIGHT_PALETTE],
  ["dark", DARK_PALETTE]
] as [string, DocumentPalette][])("the %s document palette", (_name, palette) => {
  test("reads every ink at 4.5:1 or better on every surface", () => {
    for (const name of [...INKS, ...SURFACES, ...TINTS.flat()]) {
      expect(palette[name]).toMatch(/^#[0-9a-f]{6}$/);
    }

    const short = INKS.flatMap((ink) => SURFACES.map((surface) => ({ ink, surface, ratio: ratio(palette[ink]!, palette[surface]!) }))).filter((pair) => pair.ratio < 4.5);

    expect(short).toEqual([]);
  });

  test("reads every tone at 4.5:1 or better on its own tint", () => {
    const short = TINTS.map(([ink, tint]) => ({ ink, tint, ratio: ratio(palette[ink]!, palette[tint]!) })).filter((pair) => pair.ratio < 4.5);

    expect(short).toEqual([]);
  });
});
