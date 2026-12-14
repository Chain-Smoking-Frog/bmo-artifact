<template>
  <!-- The password of a document's share link (docs/artifact.md, 「Where a person reads it」): with no live link, one
       line saying to make it in sharing first; with one, a switch that guards it and the password, saved together from
       the foot. bmo-ui's share dialog takes no part a host brings, so this stands as a small dialog of its own beside
       it. -->
  <SettingsDialog v-model:open="open" :title="$t('artifact.title.link_password')" :description="props.subject" :dirty="changes">
    <ContentSkeleton v-if="loading" :label="$t('artifact.status.link_loading')">
      <div class="flex flex-col gap-2" data-link-password-skeleton>
        <SkeletonLine size="base" width="w-24" />
        <SkeletonBar class="h-8 w-full rounded-md" />
      </div>
    </ContentSkeleton>

    <p v-else-if="link === null && failed === ''" class="text-sm text-muted" data-no-link>{{ $t("artifact.status.no_link") }}</p>

    <UForm v-else-if="link !== null" id="artifact-link-password-form" :state="draft" class="flex flex-col gap-4" @submit="save">
      <UFormField :label="$t('artifact.label.password_guard')" name="guarded">
        <USwitch v-model="draft.guarded" data-link-password-guarded />
      </UFormField>

      <UFormField
        v-if="draft.guarded"
        :label="link.password ? $t('artifact.label.new_password') : $t('artifact.label.password')"
        :description="link.password ? $t('artifact.message.password_kept') : $t('artifact.message.password_length')"
        name="password"
        :error="refusal === '' ? false : refusal"
      >
        <UInput
          v-model="draft.password"
          :type="shown ? 'text' : 'password'"
          autocomplete="new-password"
          :maxlength="128"
          class="w-full"
          :ui="{ trailing: 'pe-1' }"
          data-link-password-field
        >
          <template #trailing>
            <IconButton
              :label="shown ? $t('artifact.action.hide_password') : $t('artifact.action.show_password')"
              :icon="shown ? 'i-material-symbols-visibility-off-outline' : 'i-material-symbols-visibility-outline'"
              size="sm"
              :aria-pressed="shown"
              @click="shown = !shown"
            />
          </template>
        </UInput>
      </UFormField>
    </UForm>

    <UAlert v-if="failed !== ''" color="error" variant="subtle" :description="failed" />

    <template #footer="{ close }">
      <UButton color="neutral" variant="ghost" :label="$t('common.action.cancel')" @click="close()" />
      <UButton
        v-if="link !== null"
        type="submit"
        form="artifact-link-password-form"
        :label="$t('common.action.save')"
        :loading="saving"
        :disabled="saving || !changes.dirty.value || !valid"
        data-link-password-save
      />
    </template>
  </SettingsDialog>
</template>

<script setup lang="ts">
import { useOpenedWith } from "bmo-ui/app/domain/form-save";
import { failureText } from "bmo-ui/app/domain/errors";
import { useI18n } from "vue-i18n";

import { setSharePassword, shareOf } from "../domain/artifact";
import { linkEnded } from "../domain/shared-document";

import type { ArtifactShare } from "../../shared/types";

// The link is read afresh each time the dialog opens. A password is 4 to 128 characters (docs/api.md, 「Share links」);
// a link that already has one keeps it while the field is left empty.

interface Props {
  documentId: number;
  // The document's title, which the screen behind the dialog does not say where it is read.
  subject?: string;
}

const props = withDefaults(defineProps<Props>(), { subject: undefined });
const open = defineModel<boolean>("open", { default: false });

const { t } = useI18n();

const MIN = 4;
const MAX = 128;

const link = ref<ArtifactShare | null>(null);
const loading = ref(false);
const draft = reactive({ guarded: false, password: "" });
const shown = ref(false);
const saving = ref(false);
const refusal = ref("");
const failed = ref("");
let generation = 0;

const changes = useOpenedWith(() => draft, { open, ready: () => !loading.value });

// What the save would send is a password of the length the service takes, or nothing where it would change none.
const valid = computed(() => {
  if (!draft.guarded || draft.password === "") return !draft.guarded || link.value?.password === true;

  return [...draft.password].length >= MIN && [...draft.password].length <= MAX;
});

async function read(): Promise<void> {
  const mine = ++generation;

  loading.value = true;
  failed.value = "";
  refusal.value = "";
  shown.value = false;

  try {
    const standing = await shareOf(props.documentId);

    if (mine !== generation) return;

    link.value = standing;
    Object.assign(draft, { guarded: standing?.password === true, password: "" });
  } catch (error) {
    if (mine === generation) {
      link.value = null;
      failed.value = failureText(error, t("artifact.error.link_read_failed"));
    }
  } finally {
    if (mine === generation) loading.value = false;
  }
}

function explain(error: unknown): void {
  const code = (error as { data?: { code?: unknown } } | null)?.data?.code;

  if (code === "bad-request") refusal.value = t("artifact.error.password_length");
  else if (code === "forbidden") failed.value = t("artifact.error.password_forbidden");
  else if (code === "not-found" || linkEnded(error)) failed.value = t("artifact.error.link_ended");
  else failed.value = t("artifact.error.password_save_failed");
}

async function save(): Promise<void> {
  const current = link.value;

  if (current === null || !changes.dirty.value || !valid.value) return;

  saving.value = true;
  refusal.value = "";
  failed.value = "";

  try {
    await setSharePassword(current.token, draft.guarded ? draft.password : null);

    draft.password = "";
    open.value = false;
  } catch (error) {
    explain(error);
  } finally {
    saving.value = false;
  }
}

watch(
  open,
  (standing) => {
    if (standing) void read();
  },
  { immediate: true }
);
</script>
