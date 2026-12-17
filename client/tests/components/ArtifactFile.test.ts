import { describe, expect, test } from "bun:test";

// How a kept file stands where a document's body links it (`docs/artifact.md`, "A file in the body"). The
// components are read rather than mounted: what a card draws is what the file that ships decides.

const read = async (path: string): Promise<string> => Bun.file(new URL(path, import.meta.url)).text();
const source = await read("../../app/components/ArtifactFile.vue");
const template = source.slice(0, source.indexOf("<script"));
const script = source.slice(source.indexOf("<script"));
const body = await read("../../app/components/ArtifactBody.vue");

describe("a kept file's card", () => {
  test("draws a picture as its thumbnail at the console's avatar size, read as it comes into view, and never large", () => {
    expect(template).toContain('<UAvatar :src="props.address(props.attachment)" :alt="props.attachment.name" :icon="KIND_ICONS.image" loading="lazy" class="shrink-0 rounded-md" />');
    expect(template).not.toMatch(/<UAvatar[^>]*\ssize=/);
    expect(template).not.toMatch(/<img\b/);
  });

  test("opens a picture whole from one button holding the thumbnail and the name, named in the language pack's words", () => {
    expect(template).toContain('type="button"');
    expect(template).toContain(":aria-label=\"$t('artifact.action.view_picture', { name: props.attachment.name })\"");
    expect(template).toContain('@click="openPicture"');
    expect(script).toContain("plainPress(event) ? keptPictures(props.attachments, props.attachment, (one) => props.address(one), window.location.href) : null");
    expect(script).toContain('emit("pictures", run)');
  });

  test("hands the run to the document's one picture viewer, which also opens the body's pictures, with no list of files after the body", () => {
    expect(body).toContain('@pictures="showPictures"');
    expect(body.match(/<ArtifactPictureViewer /g)).toHaveLength(1);
    expect(body).toContain(':kept="kept"');
    expect(body).toContain("const sounds = computed(() => headSounds(props.attachments));");
    expect(body).not.toContain("ArtifactAttachments");
  });

  test("keeps every other kind's way of being read: a sound in the player, a film and a text under their rows, a page opened in a tab", () => {
    expect(template).toContain("<AudioPlayer");
    expect(template).toContain("<LoadingVideo v-if=\"props.attachment.kind === 'video'\"");
    expect(template).toContain("<ArtifactTextPreview v-else-if=\"props.attachment.kind === 'text'\"");
    expect(template).toContain("$t('artifact.action.open_page')");
  });
});
