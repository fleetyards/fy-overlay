<script setup lang="ts">
// One setting: what it does on the left, a switch or other controls on the right.
const props = defineProps<{ title: string; hint?: string; on?: boolean; disabled?: boolean }>();
const emit = defineEmits<{ change: [on: boolean] }>();

// A checkbox flips by itself; put it back, the new value comes from outside.
function change(e: Event) {
  const box = e.target as HTMLInputElement;
  const on = box.checked;
  box.checked = !!props.on;
  emit("change", on);
}
</script>

<template>
  <component :is="$slots.default ? 'div' : 'label'" class="setting" :class="{ 'setting--disabled': disabled }">
    <span class="setting__text">
      <span class="setting__title">{{ title }}</span>
      <span v-if="hint || $slots.hint" class="setting__hint"><slot name="hint">{{ hint }}</slot></span>
    </span>
    <span v-if="$slots.default" class="setting__controls"><slot /></span>
    <input v-else class="switch" type="checkbox" role="switch" :checked="on" :disabled="disabled" @change="change" />
  </component>
</template>

<style scoped>
.setting {
  display: flex;
  align-items: center;
  gap: 24px;
  min-height: 56px;
  padding: 10px 0;
  border-bottom: 1px solid var(--color-edge-faint);
}
label.setting:not(.setting--disabled) { cursor: pointer; }
.setting__text { flex: 1; min-width: 0; display: grid; gap: 1px; }
.setting__title { font-size: 0.9375rem; color: var(--color-lifted); }
.setting__hint { max-width: 62ch; font-size: 0.8125rem; color: var(--color-text-dim); }
.setting__controls { flex: none; display: flex; gap: 8px; align-items: center; }
.setting--disabled { opacity: 0.55; }

.switch {
  appearance: none;
  flex: none;
  position: relative;
  width: 40px;
  height: 22px;
  margin: 0;
  background: var(--color-control-press);
  border: 1px solid var(--color-edge);
  border-radius: 11px;
  cursor: inherit;
  transition: background-color 150ms, border-color 150ms;
}
.switch::before {
  content: "";
  position: absolute;
  inset: 3px auto 3px 3px;
  width: 14px;
  border-radius: 50%;
  background: var(--color-gray-light);
  transition: transform 150ms, background-color 150ms;
}
.switch:checked { background: var(--color-primary); border-color: var(--color-primary); }
.switch:checked::before { transform: translateX(18px); background: var(--color-on-primary); }
.switch:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 2px; }
</style>
