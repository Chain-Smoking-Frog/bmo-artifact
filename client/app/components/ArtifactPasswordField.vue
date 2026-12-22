<template>
  <UInput v-model="password" :type="shown ? 'text' : 'password'" :maxlength="128" class="w-full" :ui="{ trailing: 'pe-1' }">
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
</template>

<script setup lang="ts">
// A link's password as it is typed, hidden until the reader asks to see it.
const password = defineModel<string>({ required: true });
const shown = ref(false);
</script>
