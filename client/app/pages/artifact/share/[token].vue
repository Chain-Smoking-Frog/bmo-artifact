<template>
  <!-- One document read by somebody holding its link. It is the body, the files it keeps and the pages
       it refers to, and nothing else: no sidebar, no title bar, and no control that leads anywhere in
       this console. On a phone the side rises from the bottom edge over the text. A document that is a
       page of its own is that page filling the window, its sounds standing where the page writes them. A link with
       a password asks for it first and draws nothing of the document until it is given. -->
  <ScreenFrame class="artifact-paper">
    <div v-if="failed !== ''" role="alert" class="flex min-h-0 flex-1 items-center justify-center p-4">
      <p class="text-sm text-error">{{ failed }}</p>
    </div>

    <div v-else-if="asking" class="flex min-h-0 flex-1 items-center justify-center overflow-y-auto p-4" data-share-password>
      <UForm :state="entry" class="flex w-full max-w-sm flex-col gap-4" @submit="unlock">
        <h1 class="text-xl font-semibold">{{ $t("artifact.preview.protected_title") }}</h1>

        <UFormField :label="$t('artifact.label.password')" name="password" :error="refusal === '' ? false : refusal">
          <UInput
            v-model="entry.password"
            :type="shown ? 'text' : 'password'"
            autocomplete="current-password"
            :maxlength="128"
            class="w-full"
            :ui="{ trailing: 'pe-1' }"
            data-share-password-field
          >
            <template #trailing>
              <IconButton
                :label="shown ? $t('artifact.action.hide_password') : $t('artifact.action.show_password')"
                :icon="shown ? 'i-material-symbols-visibility-off-outline' : 'i-material-symbols-visibility-outline'"
                size="sm"
                :aria-pressed="shown"
                data-share-password-shown
                @click="shown = !shown"
              />
            </template>
          </UInput>
        </UFormField>

        <div class="flex justify-end">
          <UButton type="submit" :label="$t('artifact.action.open_link')" :loading="opening" :disabled="entry.password === '' || waitLeft > 0" data-share-password-open />
        </div>
      </UForm>
    </div>

    <ContentSkeleton v-else-if="held === null" class="p-4" :label="$t('artifact.status.document_loading')">
      <SkeletonText :lines="8" size="base" lastWidth="w-2/5" />
    </ContentSkeleton>

    <ArtifactPageFrame
      v-else-if="held.kind?.hosted === true"
      :key="held.document.changedAt"
      :title="held.document.title"
      :page="(asked) => sharedContentAddress(opener, asked)"
      :chrome="false"
    />

    <div v-else-if="narrow" class="flex min-h-0 flex-1 flex-col">
      <div class="min-h-0 flex-1 overflow-y-auto">
        <ArtifactBody v-bind="bodyProps" :references="() => { sideOpen = true; }" />
      </div>

      <UDrawer v-model:open="sideOpen" :title="$t('artifact.title.references_count', { n: countText(held.references.length) })" :ui="FULL_SHEET">
        <template #body>
          <div class="min-h-0 flex-1 overflow-y-auto">
            <ArtifactReferences v-bind="sideProps" @go="goTo" />
          </div>
        </template>
      </UDrawer>
    </div>

    <USplitter v-else id="artifact-share-splitter" auto-save-id="bmo-artifact-share-splitter" :items="SIDES" :ui="{ handle: SPLIT_HANDLE }" class="min-h-0 flex-1">
      <template #body>
        <div class="min-h-0 min-w-0 flex-1 overflow-y-auto">
          <ArtifactBody v-bind="bodyProps" />
        </div>
      </template>

      <template #side>
        <div class="min-h-0 min-w-0 flex-1 overflow-y-auto">
          <ArtifactReferences v-bind="sideProps" @go="goTo" />
        </div>
      </template>
    </USplitter>
  </ScreenFrame>
</template>

<script setup lang="ts">
import { failureText } from "bmo-ui/app/domain/errors";
import { countText } from "bmo-ui/app/domain/numbers";
import { useNarrow } from "bmo-ui/app/domain/screen";
import { scrollWithin } from "bmo-ui/app/domain/scroll-within";
import { FULL_SHEET, SPLIT_HANDLE } from "bmo-ui/app/domain/side-parts";
import { useI18n } from "vue-i18n";

import { DOCUMENT_PALETTE } from "../../../../shared/document-design";
import { SHARE_ROBOTS, previewDescription, shareHeadTags } from "../../../../shared/share-head";
import { followHeadings } from "../../../domain/contents-follow";
import { activeEntry, bodyWithoutRepeatedTitle, contentsOf } from "../../../domain/document-view";
import {
  linkEnded,
  openSharedLink,
  passHeldFor,
  passNeeded,
  passwordWrong,
  readSharedAttachments,
  readSharedContent,
  readSharedDocument,
  readSharedKind,
  readSharedLink,
  readSharedReference,
  readSharedReferences,
  sharedAttachmentAddress,
  sharedContentAddress,
  sharedEventsAddress,
  sharedPictureAddress,
  sharedReferenceImageAddress
} from "../../../domain/shared-document";
import { followDocument } from "../../../domain/document-follow";
import { visitorToken } from "../../../domain/visitor";

import type { SplitterItem } from "@nuxt/ui";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind, ArtifactReference } from "../../../../shared/types";

// What a share link opens. Every read the page makes carries its token and reads the one document the link
// opens: the document, its kind, its file, its files and the pages it refers to. They are the share reads the
// manifest names, which whoever serves the screen relays to a reader with no sign-in (`docs/api.md`, "Share
// links"; bmo-ui's `docs/console-bundles.md`, "Share pages"). A link with a password reads only itself on its token:
// the password opens a pass, kept in this tab's session storage under the token, and every read carries the pass in
// the token's place.

definePageMeta({ layout: false });

const { t } = useI18n();
const SIDES: SplitterItem[] = [
  { slot: "body", minSize: 40, defaultSize: 72 },
  { slot: "side", minSize: 16, defaultSize: 28 }
];

const route = useRoute();
const narrow = useNarrow("(max-width: 1023px)");
const sideOpen = ref(false);
const token = computed(() => String(route.params.token ?? ""));
// The pass the link's password opened, where it has one.
const pass = ref<string | null>(null);
// What every read of the document names: the pass where one is held, the token otherwise.
const opener = computed(() => pass.value ?? token.value);

interface Held {
  document: ArtifactDocument;
  kind: ArtifactKind | null;
  markdown: string;
  attachments: ArtifactAttachment[];
  references: ArtifactReference[];
}

const held = ref<Held | null>(null);
const failed = ref("");
let generation = 0;
let gone = false;

// The password asked for, and why the last try was refused.
const asking = ref(false);
const entry = reactive({ password: "" });
const shown = ref(false);
const opening = ref(false);
const refusal = ref("");
// Until when the link is held after wrong passwords, and the whole seconds left of it, counted down.
const heldUntil = ref(0);
const now = ref(Date.now());
let ticking: ReturnType<typeof setInterval> | null = null;
const waitLeft = computed(() => Math.max(0, Math.ceil((heldUntil.value - now.value) / 1000)));

onScopeDispose(() => {
  generation++;
  gone = true;
  if (ticking !== null) clearInterval(ticking);
});

// A kind's name in the pack's word for it, and as written where the pack has none.
function kindWordOf(name: string): string {
  const key = `artifact.kind.${name}`;
  const said = t(key);

  return said === key ? name : said;
}

const kindText = computed(() => kindWordOf(held.value?.document.kind ?? ""));
const contents = computed(() => contentsOf(held.value?.markdown ?? "", held.value?.kind?.contentsDepth ?? 2));

const bodyProps = computed(() => ({
  title: held.value?.document.title ?? "",
  kind: kindText.value,
  markdown: held.value?.markdown ?? "",
  slugs: contents.value.slugs,
  attachments: held.value?.attachments ?? [],
  address: (attachment: ArtifactAttachment, download = false) => sharedAttachmentAddress(opener.value, attachment.id, download)
}));

// The last heading the text has been scrolled past, which the contents beside it mark the section of. A text drawn in
// another box, as the width crosses, stands at its top again.
const passed = ref<string | null>(null);
let unfollowHeadings: (() => void) | null = null;

watch(narrow, () => {
  passed.value = null;
});

const sideProps = computed(() => ({
  contents: contents.value.entries,
  active: activeEntry(contents.value.entries, contents.value.slugs, passed.value),
  references: held.value?.references ?? [],
  image: (reference: ArtifactReference) => sharedReferenceImageAddress(opener.value, reference.id),
  read: (reference: ArtifactReference) => readSharedReference(opener.value, reference.id)
}));

async function goTo(slug: string): Promise<void> {
  sideOpen.value = false;
  await nextTick();

  const target = document.querySelector(`[data-heading="${CSS.escape(slug)}"]`);

  if (target !== null) scrollWithin(target, "start");
}

// What the link reads as before it is opened is read while the page is rendered on the server, so the
// page goes out with the document's own head and a chat app drawing a preview of the link reads it
// without running anything. A link that opens nothing has no head of its own, and one with a password a bare card
// naming nothing of its document.
const link = useRequestURL({ xForwardedHost: true });
const { data: head } = await useAsyncData(`artifact-share-head:${token.value}`, async () => {
  try {
    const shared = await readSharedLink(token.value);
    const preview = { link: shared.url, siteName: t("artifact.preview.site_name"), locale: t("artifact.preview.locale") };

    if (shared.password === true) return { ...preview, title: t("artifact.preview.protected_title"), description: null, image: null };

    const [document, kind] = await Promise.all([readSharedDocument(token.value), readSharedKind(token.value)]);

    // A document that keeps no picture has none to show.
    const image = document.hasPicture ? new URL(sharedPictureAddress(token.value), link.origin).toString() : null;
    // The kind's word leads the description where the page names the kind over the title, as it does for
    // every document but a page.
    const kindWord = kind.hosted ? null : kindWordOf(document.kind);
    const description = previewDescription(document.description, kindWord, (word, said) =>
      t("artifact.preview.described", { kind: word, description: said })
    );

    return { ...preview, title: document.title, description, image };
  } catch {
    return null;
  }
});
const tags = computed(() => (head.value === null || head.value === undefined ? null : shareHeadTags(head.value)));

// The page stands on the document paper from its first frame, the skeleton included.
useHead({
  title: computed(() => (tags.value === null ? t("artifact.title.screen") : tags.value.title.slice(0, 60))),
  meta: computed(() => tags.value?.meta ?? [SHARE_ROBOTS]),
  link: computed(() => (tags.value === null ? [] : [{ rel: "canonical", href: tags.value.canonical }])),
  style: [{ key: "document-palette", innerHTML: DOCUMENT_PALETTE }]
});

// The document read whole. A quiet read is one made on a change the stream told of: it leaves the screen as it stands
// where it finds the document as held and where it fails for a moment, and says the link ended where it has.
async function load(quiet = false): Promise<boolean> {
  const mine = ++generation;

  if (!quiet) failed.value = "";

  try {
    // The browser's read of the page is kept as it opens the document, once a day for this browser.
    const [document, kind] = await Promise.all([
      readSharedDocument(opener.value, quiet ? undefined : visitorToken()),
      readSharedKind(opener.value)
    ]);
    const [markdown, attachments, references] = await Promise.all([
      kind.hosted ? Promise.resolve("") : readSharedContent(opener.value),
      readSharedAttachments(opener.value),
      readSharedReferences(opener.value)
    ]);

    // The body is held as the screen draws it: a heading at its head saying the title again is left out, so
    // the title stands once under the masthead (docs/artifact.md, "How a document is drawn").
    if (mine === generation) {
      const read = { document, kind, markdown: bodyWithoutRepeatedTitle(markdown, document.title), attachments, references };

      if (!quiet || JSON.stringify(read) !== JSON.stringify(held.value)) held.value = read;

      failed.value = "";
    }

    return true;
  } catch (error) {
    if (mine !== generation) return false;

    if (passNeeded(error)) {
      ask();

      return false;
    }

    const ended = linkEnded(error);

    if (ended) failed.value = t("artifact.error.link_ended");
    else if (!quiet) failed.value = failureText(error, t("artifact.error.open_failed"));

    return !ended;
  }
}

// The document followed while the page is open (docs/artifact.md, 「Where a person reads it」): each change the link's
// stream tells of reads it again in place, so the parts that changed change where they stand, and the page stops
// following once the link has ended or its pass no longer holds.
let following: { stop: () => void } | null = null;

function begin(): void {
  void load();
  following?.stop();
  following = followDocument(sharedEventsAddress(opener.value), {
    changed: () => void load(true),
    reread: () => load(true)
  });
}

// The pass dropped, the document with it, and the password asked for again.
function ask(): void {
  following?.stop();
  following = null;
  sessionStorage.removeItem(token.value);
  pass.value = null;
  held.value = null;
  asking.value = true;
}

// A pass this tab already holds opens the document at once; otherwise the link is read first, so a link with a
// password is asked of no document read before its password is given. A link that cannot be read is left to the
// document's reads to say what it opens.
async function start(): Promise<void> {
  const kept = sessionStorage.getItem(token.value);

  if (kept !== null) {
    pass.value = kept;
    begin();

    return;
  }

  const locked = await readSharedLink(token.value).then(
    (shared) => shared.password === true,
    () => false
  );

  if (gone) return;

  if (locked) asking.value = true;
  else begin();
}

function holdFor(seconds: number): void {
  heldUntil.value = Date.now() + seconds * 1000;
  now.value = Date.now();

  if (ticking !== null) clearInterval(ticking);

  ticking = setInterval(() => {
    now.value = Date.now();

    if (waitLeft.value > 0) return;

    if (ticking !== null) clearInterval(ticking);
    ticking = null;
    refusal.value = "";
  }, 1000);
}

// A wait left, in whole seconds under a minute and in whole minutes over it.
function waitText(seconds: number): string {
  return seconds < 60 ? t("artifact.label.wait_seconds", { n: countText(seconds) }) : t("artifact.label.wait_minutes", { n: countText(Math.ceil(seconds / 60)) });
}

const heldText = computed(() => t("artifact.error.too_many_attempts", { wait: waitText(waitLeft.value) }));

watch(heldText, (said) => {
  if (waitLeft.value > 0) refusal.value = said;
});

async function unlock(): Promise<void> {
  if (entry.password === "" || waitLeft.value > 0 || opening.value) return;

  opening.value = true;
  refusal.value = "";

  try {
    const opened = await openSharedLink(token.value, entry.password);

    if (gone) return;

    sessionStorage.setItem(token.value, opened.pass);
    pass.value = opened.pass;
    entry.password = "";
    shown.value = false;
    asking.value = false;
    begin();
  } catch (error) {
    const wait = passHeldFor(error);

    if (wait !== null) {
      holdFor(wait);
      refusal.value = heldText.value;
    } else if (passwordWrong(error)) refusal.value = t("artifact.error.wrong_password");
    else if (linkEnded(error)) failed.value = t("artifact.error.link_ended");
    else refusal.value = t("artifact.error.open_failed");
  } finally {
    opening.value = false;
  }
}

onMounted(() => {
  unfollowHeadings = followHeadings((slug) => (passed.value = slug));
  void start();
});

onBeforeUnmount(() => {
  following?.stop();
  following = null;
  unfollowHeadings?.();
});
</script>
