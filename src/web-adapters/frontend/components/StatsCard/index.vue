<script setup lang="ts">
// The web app's card about a thing, in its compact form for a place under the pointer.
import { useI18n } from "@/shared/composables/useI18n";
import type { StatsCardBadge, StatsCardKind, StatsCardStatus } from "@/frontend/components/StatsCard/types";

const props = defineProps<{
  compact?: boolean;
  title: string;
  kind: StatsCardKind;
  category?: string;
  subtitle?: string;
  status?: StatsCardStatus;
  image?: string;
  description?: string;
  badges: StatsCardBadge[];
  to?: unknown;
  loading?: boolean;
  unavailable?: boolean;
}>();
defineEmits<{ navigate: [] }>();

const { t } = useI18n();
const PER_ROW = 3;

const eyebrow = computed(() => [t(`labels.statsCard.types.${props.kind}`), props.category].filter(Boolean).join(" · "));
const columns = computed(() => Math.min(PER_ROW, props.badges.filter((b) => !b.wide).length) || 1);
/** The last of a short row runs to the card's edge. */
const span = (badge: StatsCardBadge, i: number) => {
  const plain = props.badges.filter((b) => !b.wide).length;
  if (badge.wide) return "1 / -1";
  return i === plain - 1 && plain > PER_ROW && plain % PER_ROW ? `span ${PER_ROW - (plain % PER_ROW) + 1}` : undefined;
};
</script>

<template>
  <div class="about" data-test="stats-card">
    <div v-if="image && !loading" class="about__media"><img :src="image" alt="" /></div>
    <div class="about__head">
      <span v-if="$slots.icon" class="about__icon about__icon--drawn"><slot name="icon" /></span>
      <span v-else-if="$slots.glyph" class="about__icon"><slot name="glyph" /></span>
      <div class="about__names">
        <div class="about__top">
          <span class="about__label">{{ eyebrow }}</span>
          <span v-if="status && !loading" class="about__status" :class="`about__status--${status.tone}`">{{ status.label }}</span>
        </div>
        <b>{{ title }}</b>
        <small v-if="subtitle && !loading">{{ subtitle }}</small>
      </div>
    </div>
    <p v-if="loading" class="about__note">{{ t("labels.statsCard.loading", { name: title }) }}</p>
    <p v-else-if="unavailable" class="about__note">{{ t("labels.statsCard.unavailable") }}</p>
    <template v-else>
      <div v-if="badges.length" class="about__specs" :style="{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }">
        <div v-for="(badge, i) in badges" :key="badge.key" :style="{ gridColumn: span(badge, i) }">
          <span class="about__label">{{ badge.label }}</span>
          <b>{{ badge.value }}<small v-if="badge.unit"> {{ badge.unit }}</small></b>
        </div>
      </div>
      <p v-if="description" class="about__text">{{ description }}</p>
    </template>
  </div>
</template>

<style scoped>
.about { width: 320px; max-width: 100%; }
.about__media img { display: block; width: 100%; height: 130px; object-fit: cover; border-bottom: 1px solid var(--color-edge-soft); }
.about__head { display: flex; gap: 12px; padding: 13px 15px 11px; }
.about__icon { display: flex; flex: none; align-items: center; justify-content: center; width: 36px; height: 36px; font-size: 16px; color: var(--color-primary); background: color-mix(in srgb, var(--color-primary) 15%, transparent); border: 1px solid color-mix(in srgb, var(--color-primary) 40%, transparent); border-radius: var(--radius-control); }
.about__icon--drawn { background: none; border: 0; }
.about__names { display: flex; flex: 1; flex-direction: column; gap: 2px; min-width: 0; }
.about__names b { font-size: 1rem; line-height: 1.3; color: var(--color-lifted); }
.about__names small { font-size: 0.8rem; color: var(--color-text-dim); }
.about__top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.about__label { overflow: hidden; font-family: Orbitron, sans-serif; font-size: 0.625rem; letter-spacing: 0.08em; text-overflow: ellipsis; text-transform: uppercase; white-space: nowrap; color: var(--color-text-dim); }
.about__status { flex: none; padding: 1px 8px; font-size: 0.6875rem; font-weight: 600; background: color-mix(in srgb, currentColor 14%, transparent); border: 1px solid color-mix(in srgb, currentColor 40%, transparent); border-radius: 999px; }
.about__status--success { color: var(--color-success); }
.about__status--warning { color: var(--color-warning); }
.about__status--danger { color: var(--color-danger); }
.about__status--neutral { color: var(--color-text-dim); }
.about__specs { display: grid; gap: 1px; background: var(--color-edge-soft); border-block: 1px solid var(--color-edge-soft); }
.about__specs > div { display: flex; flex-direction: column; gap: 3px; min-width: 0; padding: 7px 12px; background: #202428; }
.about__specs b { overflow: hidden; font-size: 0.84375rem; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.about__specs small { font-size: 0.6875rem; color: var(--color-text-dim); }
.about__text { display: -webkit-box; margin: 12px 15px 14px; overflow: hidden; font-size: 0.8rem; line-height: 1.5; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
.about__note { margin: 0; padding: 0 15px 14px; font-size: 0.8rem; color: var(--color-text-dim); }
</style>
