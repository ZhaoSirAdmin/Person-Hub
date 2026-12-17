<script setup lang="ts">
import { computed } from 'vue'
import Icon from './Icon.vue'
import type { Person } from '../types'
import { formatDate, maskIdCard } from '../lib/format'
import { copyText } from '../lib/clipboard'
import { listMinWidth, type ListColumnDef } from '../lib/listColumns'

const props = defineProps<{
  persons: Person[]
  selectedDir: string
  maskId: boolean
  sortKey: 'name' | 'certs' | 'updated'
  /** 当前要画的列（已按设置排好序、去掉隐藏的）；表头和每行都按它生成 */
  columns: ListColumnDef[]
  /** 只读（局域网共享页）：编辑 / 删除按钮不显示 */
  readonly?: boolean
}>()

const emit = defineEmits<{
  select: [string]
  edit: [Person]
  remove: [Person]
  sort: ['name' | 'certs' | 'updated']
  copied: [boolean, string]
}>()

/** 列宽拼成 grid-template-columns；最小值算整表最小宽度，窗口窄了横向滚不压扁 */
const gridTpl = computed(() => props.columns.map((c) => c.track).join(' '))
const minW = computed(() => listMinWidth(props.columns))

/** 复制这一行：姓名 + 身份证号 + 证件清单，制表符分隔，粘到 Excel 就是三列 */
async function copyRow(p: Person) {
  const line = [p.name || '（缺姓名）', p.idCard || '', p.types.join('、')].join('\t')
  emit('copied', await copyText(line), p.name)
}
</script>

<template>
  <div class="table">
    <div class="scroller">
      <div class="inner" :style="{ minWidth: minW + 'px' }">
        <div class="thead" :style="{ gridTemplateColumns: gridTpl }">
          <template v-for="c in columns" :key="c.id">
            <button v-if="c.sort" class="th" :title="c.hint" @click="emit('sort', c.sort)">
              {{ c.label }}
              <Icon v-if="sortKey === c.sort" name="chevron" :size="11" class="caret" />
            </button>
            <div v-else class="th" :title="c.hint">{{ c.label }}</div>
          </template>
        </div>

        <div
          v-for="p in persons"
          :key="p.dirName"
          class="trow"
          :class="{ sel: p.dirName === selectedDir }"
          :style="{ gridTemplateColumns: gridTpl }"
          @click="emit('select', p.dirName)"
        >
          <template v-for="c in columns" :key="c.id">
            <!-- 姓名：异常 / 缺件标记挂在这里 -->
            <div v-if="c.id === 'name'" class="cell c-name">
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

            <!-- 证件：数量 + 清单合在一格，带行内复制 -->
            <div v-else-if="c.id === 'certs'" class="cell c-certs">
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

            <!-- 证件数量：只显示张数 -->
            <div v-else-if="c.id === 'certCount'" class="cell c-count">
              <span class="count">{{ p.certs.length }}</span>
            </div>

            <!-- 证件清单：只显示类型名 -->
            <div v-else-if="c.id === 'certTypes'" class="cell c-types">
              <span class="types ellipsis" :title="p.types.join('、')">
                {{ p.types.length ? p.types.join('、') : '还没有证件' }}
              </span>
            </div>

            <!-- 身份证号 -->
            <div v-else-if="c.id === 'idCard'" class="cell c-id mono ellipsis" :title="p.idCard">
              {{ maskId ? maskIdCard(p.idCard) : p.idCard || '—' }}
            </div>

            <!-- 文件夹名 -->
            <div v-else-if="c.id === 'dirName'" class="cell c-dir mono ellipsis" :title="p.dirName">
              {{ p.dirName }}
            </div>

            <!-- 更新日期 -->
            <div v-else-if="c.id === 'updated'" class="cell c-date">{{ formatDate(p.updated) }}</div>

            <!-- 操作 -->
            <div v-else-if="c.id === 'actions'" class="cell c-act">
              <template v-if="!readonly">
                <button class="icon-btn" title="编辑人员" @click.stop="emit('edit', p)">
                  <Icon name="pencil" :size="14" />
                </button>
                <button class="icon-btn is-danger" title="删除人员" @click.stop="emit('remove', p)">
                  <Icon name="trash" :size="14" />
                </button>
              </template>
            </div>
          </template>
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

/* 列模板由 :style 注入（grid-template-columns）；列间距和左右留白在这里定，
   listColumns.ts 里算最小宽度用的也是这两个数 */
.thead,
.trow {
  display: grid;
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
  min-width: 0;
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
div.th {
  cursor: default;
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

.cell {
  min-width: 0;
}
.c-name {
  display: flex;
  align-items: center;
  gap: 6px;
}
.nm {
  font-weight: 500;
  color: var(--text);
}
.c-id {
  color: var(--text-sub);
  font-size: var(--fs-sm);
}
.c-dir {
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
.c-certs {
  display: flex;
  align-items: center;
  gap: 6px;
}
.c-count {
  display: flex;
  justify-content: center;
}
.c-types {
  display: flex;
  align-items: center;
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
