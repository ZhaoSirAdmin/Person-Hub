<script setup lang="ts">
import { computed, ref } from 'vue'
import Modal from './Modal.vue'
import Icon from './Icon.vue'
import type { RenamePlanItem } from '../types'

const props = defineProps<{ items: RenamePlanItem[] }>()
const emit = defineEmits<{ close: []; apply: [RenamePlanItem[]] }>()

const picked = ref<Set<string>>(new Set(props.items.map((i) => i.id)))

const dirCount = computed(() => props.items.filter((i) => i.kind === 'dir').length)
const fileCount = computed(() => props.items.filter((i) => i.kind === 'file').length)
const chosen = computed(() => props.items.filter((i) => picked.value.has(i.id)))
const allOn = computed(() => picked.value.size === props.items.length)

/** 列表里只显示「…-证件类型」，前面那串姓名+身份证号不重复占位置 */
function short(it: RenamePlanItem, name: string) {
  if (it.kind === 'dir') return name
  const prefix = it.dirRel + '-'
  return '…-' + (name.startsWith(prefix) ? name.slice(prefix.length) : name)
}

function toggle(id: string) {
  const s = new Set(picked.value)
  if (s.has(id)) s.delete(id)
  else s.add(id)
  picked.value = s
}

function toggleAll() {
  picked.value = allOn.value ? new Set() : new Set(props.items.map((i) => i.id))
}
</script>

<template>
  <Modal title="规范命名 · 先看方案再动手" @close="emit('close')">
    <div class="head">
      <div class="stat">
        <span class="n">{{ items.length }}</span>
        <span class="lb">项待改</span>
      </div>
      <div class="stat">
        <span class="n">{{ dirCount }}</span>
        <span class="lb">个文件夹</span>
      </div>
      <div class="stat">
        <span class="n">{{ fileCount }}</span>
        <span class="lb">个证件</span>
      </div>
      <div class="grow" />
      <button class="btn btn-sm btn-ghost" @click="toggleAll">{{ allOn ? '全不选' : '全选' }}</button>
    </div>
    <p class="note">只改文件名，不动文件内容。</p>

    <div class="list scroll-y">
      <label v-for="it in items" :key="it.id" class="item" :class="{ on: picked.has(it.id) }">
        <input type="checkbox" :checked="picked.has(it.id)" @change="toggle(it.id)" />
        <div class="body">
          <div class="names">
            <span class="from mono ellipsis" :title="`${it.dirRel}\\${it.fromRel}`">
              {{ short(it, it.fromRel) }}
            </span>
            <span class="arrow">→</span>
            <span class="to mono ellipsis" :title="`${it.dirRel}\\${it.toRel}`">
              {{ short(it, it.toRel) }}
            </span>
          </div>
          <div class="sub">
            <span v-if="it.kind === 'dir'" class="folder ellipsis">
              在名单目录里
            </span>
            <span v-else class="folder ellipsis" :title="it.dirRel">
              在「{{ it.dirRel }}」里
            </span>
            <span v-if="it.reason" class="why" :title="it.reason">{{ it.reason }}</span>
          </div>
        </div>
      </label>
    </div>

    <template #footer>
      <span class="hint">已选 {{ chosen.length }} 项</span>
      <div class="grow" />
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" :disabled="!chosen.length" @click="emit('apply', chosen)">
        执行改名
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.head {
  display: flex;
  align-items: center;
  gap: 18px;
  margin-bottom: 4px;
}
.stat {
  display: flex;
  align-items: baseline;
  gap: 5px;
}
.stat .n {
  font-size: var(--fs-xl);
  font-weight: 600;
  color: var(--text);
  font-variant-numeric: tabular-nums;
  line-height: 1.1;
}
.stat .lb {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.note {
  margin: 0 0 10px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

.list {
  /* 固定高度：窗口按内容收，写 vh 会自己追自己 */
  max-height: 420px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  padding: 4px;
}
.item {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 8px 9px;
  border-radius: var(--radius-mini);
  cursor: pointer;
}
.item:hover {
  background: var(--card-hi);
}
.item.on {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}
.item input {
  flex: none;
  accent-color: var(--accent);
  margin: 3px 0 0;
}
.body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.names {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--fs);
  line-height: 1.35;
}
.from {
  flex: 0 1 auto;
  min-width: 0;
  font-size: var(--fs);
  color: var(--text-dim);
  text-decoration: line-through;
  text-decoration-color: color-mix(in srgb, var(--danger) 60%, transparent);
}
.to {
  flex: 1 1 auto;
  min-width: 0;
  font-size: var(--fs);
  font-weight: 600;
  color: var(--accent);
}
.arrow {
  flex: none;
  color: var(--text-dim);
  font-size: var(--fs);
}
.sub {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.folder {
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
/* 原因只在右边占一条，单行截断，不让它把行撑成两行 */
.why {
  flex: none;
  margin-left: auto;
  max-width: 160px;
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: color-mix(in srgb, var(--warn) 80%, var(--text));
  font-size: var(--fs);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.grow {
  flex: 1;
}
</style>
