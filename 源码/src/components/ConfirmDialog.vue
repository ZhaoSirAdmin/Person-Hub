<script setup lang="ts">
import Modal from './Modal.vue'

withDefaults(
  defineProps<{
    title: string
    lines: string[]
    confirmText?: string
    danger?: boolean
  }>(),
  { confirmText: '确定', danger: false }
)
const emit = defineEmits<{ ok: []; close: [] }>()
</script>

<template>
  <Modal :title="title" @close="emit('close')">
    <div class="lines">
      <p v-for="(l, i) in lines" :key="i" :class="{ strong: i === 0 }">{{ l }}</p>
    </div>
    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn" :class="danger ? 'btn-danger-solid' : 'btn-primary'" @click="emit('ok')">
        {{ confirmText }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.lines {
  display: flex;
  flex-direction: column;
  gap: 8px;
  line-height: 1.75;
  color: var(--text-sub);
}
.lines .strong {
  color: var(--text);
  font-size: var(--fs);
  font-weight: 600;
}
</style>
