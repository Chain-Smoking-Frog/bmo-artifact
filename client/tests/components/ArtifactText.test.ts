import { describe, expect, test } from "bun:test";

// The reading of a finding's markdown is the browser's alone. The component is read rather than mounted, as the
// file that ships decides what the server carries.

const read = async (path: string): Promise<string> => Bun.file(new URL(path, import.meta.url)).text();
const source = await read("../../app/components/ArtifactText.vue");
const script = source.slice(source.indexOf("<script"));
const loader = await read("../../app/domain/finding-load.ts");

describe("a finding's text", () => {
  test("gets its HTML from the reading alone, which the browser fetches and the server never carries", () => {
    expect(script).toContain("reading.value.renderFinding(t, props.markdown, { images: props.images, files: props.files, slugs: props.slugs })");
    expect(script).toContain("await loadFindingReading()");
    expect(script).not.toMatch(/^import (?!type )[^\n]*domain\/finding-markdown"/m);
    expect(loader).toContain("if (!import.meta.client)");
    expect(loader).toContain('import("./finding-markdown")');
  });
});
