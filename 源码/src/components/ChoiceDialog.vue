<script setup lang="ts">
/**
 * 多选一确认框（目前用在「目标已有同名文件」：跳过 / 覆盖 / 改名另存）。
 *
 * 为什么不用 ConfirmDialog：那个只有「确定 / 取消」两个按钮，
 * 而冲突处理是三种处理方式，硬塞进「确定」里等于替用户拍板。
 */
import Modal from './Modal.vue'

export type Choice = { key: string; label: string; tone?: 'primary' | 'danger' | 'default' }

withDefaults(defineProps<{ title: string; lines: string[]; choices: Choice[] }>(), {
  lines: () => [],
})
const emit = defineEmits<{ close: []; pick: [string] }>()

function cls(tone?: string) {
  if (tone === 'primary') return 'btn-primary'
  if (tone === 'danger') return 'btn-danger-solid'
  return ''
}
</script>

<template>
  <Modal :title="title" @close="emit('close')">
    <div class="lines">
      <p v-for="(l, i) in lines" :key="i" :class="{ strong: i === 0 }">{{ l }}</p>
    </div>
    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <div class="grow" />
      <button
        v-for="c in choices"
        :key="c.key"
        class="btn"
        :class="cls(c.tone)"
        @click="emit('pick', c.key)"
      >
        {{ c.label }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.lines {
  display: flex;
  flex-direction: column;
  gap: 7px;
  line-height: 1.75;
  color: var(--text-sub);
}
.lines .strong {
  color: var(--text);
  font-size: var(--fs);
  font-weight: 600;
}
.grow {
  flex: 1;
}
</style>
