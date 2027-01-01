<script setup lang="ts">
// Picks a ship. The web app opens a dialog with filters; here it is a search
// through the catalogue the overlay already holds.
import { useQuery } from "@tanstack/vue-query";
import BaseSelect from "@/shared/components/base/Select/index.vue";
import { useI18n } from "@/shared/composables/useI18n";
import { loadDataset } from "../../../../../lib/data";

defineProps<{ name: string; label: string; modelValue?: string }>();
const emit = defineEmits<{ "update:modelValue": [slug: string | undefined] }>();

const { t } = useI18n();

const { data, isPending } = useQuery({
  queryKey: ["ships"],
  queryFn: async () =>
    (await loadDataset("live")).items
      .filter((item) => item.kind === "model")
      .map((item) => ({ label: item.name, value: item.slug, category: item.manufacturer?.code, image: item.thumb ?? item.image })),
});
</script>

<template>
  <BaseSelect :name="name" :label="label" :options="data ?? []" :waiting="isPending" :model-value="modelValue" :prompt="t('labels.selectModel')" searchable nullable @update:model-value="emit('update:modelValue', $event)" />
</template>
