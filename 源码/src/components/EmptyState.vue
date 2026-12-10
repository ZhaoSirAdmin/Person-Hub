<script setup lang="ts">
import Icon from './Icon.vue'

defineProps<{ icon?: string; title: string; desc?: string; action?: string }>()
const emit = defineEmits<{ action: [] }>()
</script>

<template>
  <div class="empty">
    <div class="ring">
      <Icon :name="icon || 'folder'" :size="26" />
    </div>
    <h3>{{ title }}</h3>
    <p v-if="desc">{{ desc }}</p>
    <button v-if="action" class="btn btn-primary" @click="emit('action')">{{ action }}</button>
  </div>
</template>

<style scoped>
.empty {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px;
  text-align: center;
}
.ring {
  width: 56px;
  height: 56px;
  display: grid;
  place-items: center;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--accent);
  margin-bottom: 2px;
}
h3 {
  font-size: var(--fs);
  font-weight: 600;
}
p {
  max-width: 460px;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  line-height: 1.7;
}
.btn {
  margin-top: 6px;
}
</style>
