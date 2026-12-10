<script setup lang="ts">
import Icon from './Icon.vue'
import type { ToastItem } from '../types'

defineProps<{ items: ToastItem[] }>()
</script>

<template>
  <div class="toasts">
    <TransitionGroup name="toast">
      <div v-for="t in items" :key="t.id" class="toast" :class="t.kind">
        <Icon :name="t.kind === 'bad' ? 'alert' : t.kind === 'ok' ? 'check' : 'info'" :size="14" />
        <span>{{ t.text }}</span>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toasts {
  position: absolute;
  right: calc(var(--pad) + 2px);
  bottom: calc(var(--pad) + 2px);
  z-index: 90;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 8px;
  pointer-events: none;
}

.toast {
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: 420px;
  padding: 8px 12px;
  border-radius: var(--radius-box);
  border: 1px solid var(--border-hi);
  background: var(--card-hi);
  box-shadow: var(--shadow-pop);
  color: var(--text);
  font-size: var(--fs-sm);
}
.toast.ok {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
}
.toast.ok :deep(svg) {
  color: var(--ok);
}
.toast.bad {
  border-color: color-mix(in srgb, var(--danger) 50%, var(--border));
}
.toast.bad :deep(svg) {
  color: var(--danger);
}
.toast.info :deep(svg) {
  color: var(--info);
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.18s ease, transform 0.18s ease;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(6px);
}
</style>
