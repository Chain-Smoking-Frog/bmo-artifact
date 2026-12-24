<template>
  <!-- One file a document keeps, drawn where its body links it, or after a body that names it nowhere
       (docs/artifact.md, "A file in the body"), shown the way it is read — a picture as itself at the
       avatar size, opening whole in the document's picture viewer, a sound in the console's own player that
       carries its name, size and download, a film in a player that plays where it stands, a text as the
       start of it, a page as a page of its own opened in a tab, an office file opened in the office engine
       on a screen of its own — and each can be saved. -->
  <div class="flex min-w-0 flex-col gap-2" data-kept-file>
    <AudioPlayer
      v-if="props.attachment.kind === 'audio'"
      :src="props.address(props.attachment)"
      :download="props.address(props.attachment, true)"
      :name="props.attachment.name"
      :size="sizeText(props.attachment.byteCount)"
    />
    <div v-else class="flex min-w-0 items-center gap-2" data-kept-file-row>
      <button
        v-if="props.attachment.kind === 'image'"
        type="button"
        class="flex min-w-0 grow cursor-zoom-in items-center gap-2 rounded-md text-start hover:bg-elevated focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary active:bg-elevated"
        :aria-label="$t('artifact.action.view_picture', { name: props.attachment.name })"
        data-attachment-picture
        @click="openPicture"
      >
        <UAvatar :src="props.address(props.attachment)" :alt="props.attachment.name" :icon="KIND_ICONS.image" loading="lazy" class="shrink-0 rounded-md" />
        <span class="min-w-0 grow truncate text-sm font-medium text-highlighted" :title="props.attachment.name">{{ props.attachment.name }}</span>
      </button>
      <template v-else>
        <UIcon :name="KIND_ICONS[props.attachment.kind] ?? KIND_ICONS.file" class="size-5 shrink-0 text-muted" />
        <span class="min-w-0 grow truncate text-sm font-medium text-highlighted" :title="props.attachment.name">{{ props.attachment.name }}</span>
      </template>
      <span class="shrink-0 text-sm text-muted tabular-nums">{{ sizeText(props.attachment.byteCount) }}</span>
      <UTooltip v-if="props.attachment.kind === 'page'" :text="$t('artifact.action.open_page')">
        <UButton
          :to="props.address(props.attachment)"
          external
          target="_blank"
          rel="noopener noreferrer"
          size="sm"
          color="neutral"
          variant="ghost"
          icon="i-material-symbols-open-in-new"
          :aria-label="$t('artifact.action.open_page')"
        />
      </UTooltip>
      <UTooltip v-if="props.opens?.(props.attachment)" :text="$t('artifact.action.open_file')">
        <UButton
          :to="props.opens(props.attachment)!"
          size="sm"
          color="neutral"
          variant="ghost"
          icon="i-material-symbols-edit-document-outline"
          :aria-label="$t('artifact.action.open_file')"
          data-attachment-office
        />
      </UTooltip>
      <UTooltip :text="$t('artifact.action.download')">
        <UButton
          :to="props.address(props.attachment, true)"
          external
          download
          size="sm"
          color="neutral"
          variant="ghost"
          icon="i-material-symbols-download"
          :aria-label="$t('artifact.action.download')"
        />
      </UTooltip>
    </div>

    <LoadingVideo v-if="props.attachment.kind === 'video'" :src="props.address(props.attachment)" class="max-w-full" />
    <ArtifactTextPreview v-else-if="props.attachment.kind === 'text'" :src="props.address(props.attachment)" />
  </div>
</template>

<script setup lang="ts">
import { keptPictures, plainPress } from "../domain/document-pictures";
import { sizeText } from "../domain/sizes";

import type { PictureRun } from "../../shared/document-pictures";
import type { ArtifactAttachment } from "../../shared/types";

interface Props {
  attachment: ArtifactAttachment;
  // Every file the document keeps, whose pictures the viewer walks.
  attachments: readonly ArtifactAttachment[];
  // Where one of them is served, and where it is taken to be saved.
  address: (attachment: ArtifactAttachment, download?: boolean) => string;
  // Where an office file opens in the office engine, none for a file the engine does not read or a reader it does
  // not open files for (docs/artifact.md, "Office files").
  opens?: ((attachment: ArtifactAttachment) => string | null) | null;
}

const props = withDefaults(defineProps<Props>(), { opens: null });

// A picture among the files opens whole in the document's picture viewer, among the other pictures
// the files hold.
const emit = defineEmits<{ pictures: [run: PictureRun] }>();

function openPicture(event: MouseEvent): void {
  const run = plainPress(event) ? keptPictures(props.attachments, props.attachment, (one) => props.address(one), window.location.href) : null;

  if (run !== null) emit("pictures", run);
}

// The icon each kind of file is marked with.
const KIND_ICONS: Record<string, string> = {
  image: "i-material-symbols-image-outline",
  audio: "i-material-symbols-music-note",
  video: "i-material-symbols-movie-outline",
  text: "i-material-symbols-description-outline",
  page: "i-material-symbols-web",
  file: "i-material-symbols-draft-outline"
};
</script>
