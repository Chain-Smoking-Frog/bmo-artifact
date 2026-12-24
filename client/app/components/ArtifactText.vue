<template>
  <!-- The finding's markdown as it was answered, until the reading is in the browser: this is what
       the server draws and what the browser draws on its first pass, so the two agree and the place
       is never empty. The HTML replaces it once the reading has arrived, and only ever after
       cleaning. -->
  <div v-if="drawn === null" v-bind="$attrs" class="break-words whitespace-pre-wrap">{{ props.markdown }}</div>
  <div
    v-else
    ref="shown"
    v-bind="$attrs"
    class="markdown markdown--finding"
    @click="onPress"
    @pointerover="onPointerOver"
    @pointerout="onPointerOut"
    v-html="drawn"
  />

  <!-- The blocks markdown has no form for, each drawn with its component into the place the reading
       left for it in the HTML above. They are teleported rather than mounted apart so they stand
       inside this screen's own component tree and take what it provides. -->
  <Teleport v-for="block in blocks" :key="block.key" :to="block.place">
    <ArtifactFold v-if="block.block.kind === 'fold'" :label="block.block.label" :html="block.block.html" />
    <ArtifactGallery v-else-if="block.block.kind === 'gallery'" :slides="block.block.slides" />
    <ArtifactMap v-else-if="block.block.kind === 'map'" :query="block.block.query" />
    <template v-else-if="props.kept">
      <ArtifactFile
        v-for="file in filesNamed(block.block.href)"
        :key="file.id"
        :attachment="file"
        :attachments="props.kept.attachments"
        :address="props.kept.address"
        :opens="props.kept.opens"
        @pictures="emit('pictures', $event)"
      />
    </template>
  </Teleport>

  <!-- The source a footnote mark cites, brought forward (docs/artifact.md, "How a document is drawn"): over the mark
       in a popover where the pointer rests on it, and in a dialog centred on the screen where a finger taps it. -->
  <UPopover v-model:open="sourceOpen" :reference="sourceMark ?? undefined" :content="SOURCE_PLACE" arrow>
    <template #content>
      <div v-if="source !== null" class="max-w-[min(40rem,calc(100vw-1rem))] p-3" data-mark-source @pointerenter="holdSource" @pointerleave="leaveSource">
        <ArtifactMarkSource :source="source" />
      </div>
    </template>
  </UPopover>

  <UModal v-model:open="dialogOpen" :title="$t('artifact.title.source', { mark: source?.mark ?? '' })" :ui="{ content: 'max-w-sm' }">
    <template #content>
      <div v-if="source !== null" data-mark-dialog>
        <div class="p-4">
          <ArtifactMarkSource :source="source" />
        </div>
        <div class="border-t border-default p-2">
          <UButton block color="neutral" variant="ghost" :label="$t('common.action.close')" @click="dialogOpen = false" />
        </div>
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { drawCharts } from "bmo-ui/app/domain/chart";
import { colourCode, forgetCode } from "bmo-ui/app/domain/code-colour";
import { copyFromPress } from "bmo-ui/app/domain/code-copy";
import { drawDiagrams } from "bmo-ui/app/domain/diagram";
import { useDarkScheme } from "bmo-ui/app/domain/scheme";
import { useI18n } from "vue-i18n";

import { copyText } from "../domain/copy";
import { keptFile } from "../domain/document-view";
import { FINDING_BLOCK_PLACES, findingBlock } from "../domain/finding-blocks";
import { findingReading, loadFindingReading } from "../domain/finding-load";
import { drawKeptPictures } from "../domain/drawn-pictures";
import { changeInPlace, rememberBlocks } from "../domain/text-changes";
import { useMarkSource } from "../domain/mark-source";

import type { FindingBlock } from "../domain/finding-blocks";
import type { ImageSource } from "../domain/finding-markdown";
import type { PictureRun } from "../../shared/document-pictures";
import type { ArtifactAttachment } from "../../shared/types";

// One finding's text, standing as the formatting it was written for (`docs/layout.md`, "The console
// plugin bundle"). The read API has already turned its structure lines into markdown; how that
// markdown is read is the finding reading's (see domain/finding-markdown).

interface Props {
  markdown: string;
  // Where the files of the document the finding belongs to are served, for a picture or a link that
  // names one by its name.
  files?: ImageSource;
  // Those files themselves, for the card drawn where the text links one.
  kept?: {
    attachments: readonly ArtifactAttachment[];
    address: (attachment: ArtifactAttachment, download?: boolean) => string;
    opens: ((attachment: ArtifactAttachment) => string | null) | null;
  } | null;
  // The mark each heading takes, in the order they stand, so the contents beside the text can steer
  // to one.
  slugs?: readonly string[];
}

// The text stands beside the blocks teleported into it, so what a caller puts on this component is
// put on the text itself rather than left to fall through a root there is not one of.
defineOptions({ inheritAttrs: false });

const props = defineProps<Props>();

// The addresses of the kept files the text on the page draws or links; a picture was pressed on a file's card.
const emit = defineEmits<{ named: [addresses: ReadonlySet<string>]; pictures: [run: PictureRun] }>();
const shown = useTemplateRef<HTMLElement>("shown");

// A diagram or a chart in the text is drawn, and a code block coloured, in the theme the text stands in.
const dark = useDarkScheme();

// The reading when it had already arrived before this text was drawn — except while the page is
// being hydrated, where the server drew the plain text and the browser has to draw the same.
const { t } = useI18n();
const reading = shallowRef(useNuxtApp().isHydrating ? null : findingReading());

// The text's HTML, and the addresses of the kept files the reading found named in it.
const read = computed<{ html: string; named: ReadonlySet<string> } | null>(() => {
  if (reading.value === null) return null;

  const named = new Set<string>();
  const files: ImageSource = (href) => {
    const address = props.files?.(href) ?? null;

    if (address !== null) named.add(address);

    return address;
  };

  return { html: reading.value.renderFinding(t, props.markdown, { files, slugs: props.slugs }), named };
});
const html = computed<string | null>(() => read.value?.html ?? null);

// The HTML on the page. A text already on the page that changes is changed in place, block by block, so what did
// not change stays as it was drawn and the reader sees only the changed blocks change (domain/text-changes); a
// text drawn for the first time, or one that cannot be changed in place, is drawn whole.
const drawn = shallowRef<string | null>(null);

// What is drawn into the text once it stands on the page: its blocks, its diagrams and charts, its code's colours
// and its pictures' copies. Each of these passes over what it has already drawn. The files it names are told with it.
function drawInto(root: HTMLElement): void {
  if (read.value !== null) emit("named", read.value.named);
  void drawDiagrams(root, dark.value);
  void drawCharts(root, dark.value);
  colourCode(root, dark.value);
  drawKeptPictures(root);
}

watch(
  html,
  async (value) => {
    if (value === null) {
      return;
    }

    // Let the text's state stand before it is read: the first call comes while the component is still being set up.
    await nextTick();

    if (value !== html.value) {
      return;
    }

    const root = shown.value;
    const changed = root === null || drawn.value === null ? null : changeInPlace(root, value);

    if (root !== null && changed !== null) {
      for (const block of changed.removed) forgetCode(block);

      keepBlocks(changed.added);

      if (sourceMark.value !== null && !sourceMark.value.isConnected) closeSource();

      drawInto(root);
      return;
    }

    blocks.value = [];
    closeSource();

    if (root !== null) {
      forgetCode(root);
    }

    drawn.value = value;
    await nextTick();

    if (shown.value !== null) {
      rememberBlocks(shown.value);
      fillBlocks(shown.value);
      drawInto(shown.value);
    }
  },
  // A text mounted once the reading is already in the browser has its HTML from the start, so the
  // first one is settled too.
  { flush: "post", immediate: true }
);

// The one file a place names, or none where the document keeps no such file.
function filesNamed(href: string): ArtifactAttachment[] {
  const file = keptFile(props.kept?.attachments ?? [], href);

  return file === null ? [] : [file];
}

// The blocks — a fold, a gallery, a map, a kept file — stand in the text as places the reading left, each filled
// with its component once the text is on the page: what the reading wrote into a place is read off it
// and cleared, and the component is teleported in. The places live in the text's own HTML, which the
// next rendering replaces whole, so the blocks are let go before that happens. A text changed in place keeps the
// blocks still standing in it and fills those of the blocks that came.
const blocks = shallowRef<{ key: number; place: HTMLElement; block: FindingBlock }[]>([]);
let blockKey = 0;

function filled(places: HTMLElement[]): { key: number; place: HTMLElement; block: FindingBlock }[] {
  return places.flatMap((place) => {
    const block = findingBlock(place);

    if (block === null) {
      return [];
    }

    place.replaceChildren();

    return [{ key: blockKey++, place, block }];
  });
}

function fillBlocks(root: HTMLElement): void {
  blocks.value = filled([...root.querySelectorAll<HTMLElement>(FINDING_BLOCK_PLACES)]);
}

function keepBlocks(added: HTMLElement[]): void {
  const places = added.flatMap((block) => [
    ...(block.matches(FINDING_BLOCK_PLACES) ? [block] : []),
    ...block.querySelectorAll<HTMLElement>(FINDING_BLOCK_PLACES)
  ]);

  blocks.value = [...blocks.value.filter((standing) => standing.place.isConnected), ...filled(places)];
}

const {
  SOURCE_PLACE,
  sourceOpen,
  dialogOpen,
  sourceMark,
  source,
  closeSource,
  holdSource,
  leaveSource,
  onPointerOver,
  onPointerOut,
  pressMark
} = useMarkSource(shown);

// A press that is no footnote mark's is the copy buttons'.
function onPress(event: MouseEvent): void {
  if (!pressMark(event)) copyFromPress(t, event, copyText);
}

onBeforeUnmount(() => {
  if (shown.value !== null) {
    forgetCode(shown.value);
  }
});

// A diagram or a chart in the text is drawn, and a code block coloured, again when its theme switches.
watch(dark, (inDark) => {
  if (shown.value !== null) {
    void drawDiagrams(shown.value, inDark);
    void drawCharts(shown.value, inDark);
    colourCode(shown.value, inDark);
  }
});

onMounted(async () => {
  if (reading.value === null) {
    reading.value = await loadFindingReading();
  }
});
</script>
