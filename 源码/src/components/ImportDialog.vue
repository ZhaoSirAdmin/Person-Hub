<script setup lang="ts">
import { computed } from 'vue'
import Modal from './Modal.vue'
import Icon from './Icon.vue'
import type { ExcelRow } from '../types'

const props = defineProps<{ rows: ExcelRow[] }>()
const emit = defineEmits<{ close: []; create: [ExcelRow[]] }>()

const ok = computed(() => props.rows.filter((r) => !r.error))
const bad = computed(() => props.rows.filter((r) => r.error))

function submit() {
  emit('create', ok.value)
}
</script>

<template>
  <Modal title="Excel 批量建人 · 预览" @close="emit('close')">
    <div class="sum">
      <span class="chip is-ok">可创建 {{ ok.length }}</span>
      <span class="chip is-bad">数据有问题 {{ bad.length }}</span>
      <span class="hint">已有的会自动跳过；只建文件夹，不生成证件。</span>
    </div>

    <div class="list scroll-y">
      <div v-for="r in rows" :key="r.row" class="row" :class="{ bad: !!r.error }">
        <span class="rn">{{ r.row }}</span>
        <span class="nm ellipsis">{{ r.name || '（空）' }}</span>
        <span class="id mono ellipsis">{{ r.idCard || '（空）' }}</span>
        <span class="st">
          <template v-if="r.error">
            <Icon name="alert" :size="12" />{{ r.error }}
          </template>
          <template v-else><Icon name="check" :size="12" />可创建</template>
        </span>
      </div>
    </div>

    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" :disabled="!ok.length" @click="submit">
        创建 {{ ok.length }} 个
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.sum {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}
.list {
  /* 用固定高度：窗口是按内容量出来再收的，写 vh 会和窗口高度互相追 */
  max-height: 380px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  padding: 4px;
}
.row {
  display: grid;
  grid-template-columns: 34px 90px 1fr 1.2fr;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: var(--radius-mini);
  font-size: var(--fs-sm);
}
.row:hover {
  background: var(--card-hi);
}
.rn {
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.nm {
  color: var(--text);
}
.id {
  color: var(--text-sub);
}
.st {
  display: flex;
  align-items: center;
  gap: 4px;
  color: var(--ok);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row.bad .st {
  color: var(--danger);
}
.row.bad .id {
  color: var(--text-dim);
}
</style>
