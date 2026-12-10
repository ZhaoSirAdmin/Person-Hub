<script setup lang="ts">
import Icon from './Icon.vue'
import type { Person } from '../types'
import { formatDate, maskIdCard } from '../lib/format'

defineProps<{
  persons: Person[]
  selectedDir: string
  maskId: boolean
  sortKey: 'name' | 'certs' | 'updated'
}>()

const emit = defineEmits<{
  select: [string]
  edit: [Person]
  remove: [Person]
  sort: ['name' | 'certs' | 'updated']
  copied: [boolean, string]
}>()

/** 复制这一行：姓名 + 身份证号 + 证件清单，制表符分隔，粘到 Excel 就是三列 */
async function copyRow(p: Person) {
  const line = [p.name || '（缺姓名）', p.idCard || '', p.types.join('、')].join('\t')
  emit('copied', await copyText(line), p.name)
}
</script>

<template>
  <div class="table">
    <div class="scroller">
      <div class="inner">
        <div class="thead">
          <button class="th c-name" @click="emit('sort', 'name')">
            姓名
            <Icon v-if="sortKey === 'name'" name="chevron" :size="11" class="caret" />
          </button>
          <button class="th c-cert" @click="emit('sort', 'certs')">
            证件
            <Icon v-if="sortKey === 'certs'" name="chevron" :size="11" class="caret" />
          </button>
          <div class="th c-id">身份证号</div>
          <button class="th c-date" @click="emit('sort', 'updated')">
            更新
            <Icon v-if="sortKey === 'updated'" name="chevron" :size="11" class="caret" />
          </button>
          <div class="th c-act">操作</div>
        </div>

        <div
          v-for="p in persons"
          :key="p.dirName"
          class="trow"
          :class="{ sel: p.dirName === selectedDir }"
          @click="emit('select', p.dirName)"
        >
          <div class="c-name">
            <span class="nm ellipsis" :title="p.name">{{ p.name || '（缺姓名）' }}</span>
            <span v-if="p.issues.length" class="chip is-bad" :title="p.issues.join('\n')">
              <Icon name="alert" :size="10" />{{ p.issues.length }}
            </span>
            <span
              v-else-if="p.missing.length"
              class="chip is-warn"
              :title="`缺：${p.missing.join('、')}`"
            >
              缺{{ p.missing.length }}
            </span>
          </div>
          <div class="c-cert">
            <span class="count">{{ p.certs.length }}</span>
            <span class="types ellipsis" :title="p.types.join('、')">
              {{ p.types.length ? p.types.join('、') : '还没有证件' }}
            </span>
            <button
              class="copy-btn"
              title="复制这一行（姓名、身份证号、证件）"
              @click.stop="copyRow(p)"
            >
              <Icon name="copy" :size="12" />
            </button>
          </div>
          <div class="c-id mono ellipsis" :title="p.idCard">
            {{ maskId ? maskIdCard(p.idCard) : p.idCard || '—' }}
          </div>
          <div class="c-date">{{ formatDate(p.updated) }}</div>
          <div class="c-act">
            <button class="icon-btn" title="编辑人员" @click.stop="emit('edit', p)">
              <Icon name="pencil" :size="14" />
            </button>
            <button class="icon-btn is-danger" title="删除人员" @click.stop="emit('remove', p)">
              <Icon name="trash" :size="14" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.table {
  height: 100%;
  min-height: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  overflow: hidden;
  background: var(--card);
}

/* 窗口窄了横向滚，列不被压扁（8.11 / 附录 C 19） */
.scroller {
  height: 100%;
  overflow: auto;
}
.inner {
  min-width: 720px;
}

.thead,
.trow {
  display: grid;
  grid-template-columns: minmax(120px, 0.9fr) minmax(160px, 1.7fr) 168px 84px 72px;
  align-items: center;
  gap: 10px;
  padding: 0 10px;
}

.thead {
  position: sticky;
  top: 0;
  z-index: 2;
  height: calc(var(--ctl-h) + 6px);
  /* 原版表头就是卡片色，比底色亮一档，跟内容区分开 */
  background: var(--card);
  border-bottom: 1px solid var(--border);
}
.th {
  display: flex;
  align-items: center;
  gap: 3px;
  border: 0;
  background: none;
  padding: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  letter-spacing: 0.02em;
  color: var(--text-sub);
  text-align: left;
  cursor: pointer;
  white-space: nowrap;
}
.th:hover {
  color: var(--text-sub);
}
.caret {
  transform: rotate(180deg);
  color: var(--accent);
}

.trow {
  height: calc(var(--ctl-h) + 14px);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 40%, transparent);
  cursor: pointer;
  transition: background 0.12s;
}
.trow:hover {
  background: var(--card-hi);
}
.trow.sel {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  box-shadow: inset 2px 0 0 var(--accent);
}

.c-name {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.nm {
  font-weight: 500;
  color: var(--text);
}
.c-id {
  color: var(--text-sub);
  font-size: var(--fs-sm);
}
.c-cert {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
/* 行内复制：平时很淡，悬停这一行才明显，不抢视线 */
.copy-btn {
  flex: none;
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border: 1px solid transparent;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  opacity: 0;
  transition: opacity 0.12s, background 0.12s, color 0.12s;
}
.trow:hover .copy-btn {
  opacity: 1;
}
.copy-btn:hover {
  background: var(--card-hi);
  border-color: var(--border);
  color: var(--text);
}
.count {
  flex: none;
  min-width: 20px;
  padding: 0 5px;
  height: 18px;
  line-height: 18px;
  text-align: center;
  border-radius: var(--radius-mini);
  background: var(--field);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  font-variant-numeric: tabular-nums;
}
.types {
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
/* 日期列固定不折行，否则「2025-09-18」会断成两行把行高撑乱 */
.c-date {
  color: var(--text-dim);
  font-size: var(--fs-sm);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.c-act {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 2px;
  opacity: 0.55;
  transition: opacity 0.12s;
}
.thead .c-act {
  opacity: 1;
}
.trow:hover .c-act,
.trow.sel .c-act {
  opacity: 1;
}
</style>
