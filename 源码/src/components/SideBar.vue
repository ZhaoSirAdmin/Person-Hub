<script setup lang="ts">
import Icon from './Icon.vue'
import type { FilterKey, SideFilter, SideStat } from '../types'
import { isShareMode } from '../api/client'

/* 筛选项由主界面按设置算好后传进来（「全部人员」永远第一项） */

defineProps<{
  counts: Record<string, number>
  stats: SideStat[]
  filters: SideFilter[]
  filter: FilterKey
  maskId: boolean
  miniOn: boolean
  version: string
  portable: boolean
  dataRoot: string
}>()

/** 构建时间：模板里直接写 __BUILD_TIME__ 会被编译成 _ctx 上找不到的属性 */
const buildTime = __BUILD_TIME__

const emit = defineEmits<{
  'update:filter': [FilterKey]
  'update:maskId': [boolean]
  'update:miniOn': [boolean]
  openData: []
  openSettings: []
}>()
</script>

<template>
  <aside class="side">
    <div class="stats" :class="`n${stats.length}`">
      <component
        :is="s.filter ? 'button' : 'div'"
        v-for="s in stats"
        :key="s.key"
        class="stat"
        :class="{ warn: s.warn, link: s.filter, on: s.filter && filter === s.filter }"
        :title="s.filter ? `筛出这一类：${s.label}` : s.label"
        @click="s.filter && emit('update:filter', s.filter)"
      >
        <b>{{ s.value }}</b>
        <span>{{ s.label }}</span>
      </component>
    </div>

    <nav class="filters">
      <button
        v-for="f in filters"
        :key="f.key"
        class="fitem"
        :class="[f.tone, { on: filter === f.key }]"
        @click="emit('update:filter', f.key)"
      >
        <span class="dot" />
        <span class="label">{{ f.label }}</span>
        <span class="n">{{ counts[f.key] }}</span>
      </button>
    </nav>

    <div class="spacer" />

    <div class="foot">
      <button
        v-if="!isShareMode()"
        class="set-btn"
        title="设置：程序配色、显示、数据目录"
        @click="emit('openSettings')"
      >
        <Icon name="gear" :size="14" />
        <span>设置</span>
        <Icon name="chevron" :size="12" class="chev" />
      </button>
      <div v-if="isShareMode()" class="meta">手机端只能看和生成，改设置请到电脑上</div>
      <div class="meta">
        <span :title="`构建时间：${buildTime}`">
          v{{ version }} · {{ portable ? '便携版' : '安装版' }}
        </span>
        <button class="link" @click="emit('openData')">数据目录</button>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.side {
  /* 窄窗口跟着收一点，给中间表格腾地方；宽了就回到 --side-w */
  width: clamp(180px, 17vw, var(--side-w));
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 12px;
  background: var(--panel);
  border-right: 1px solid var(--border);
  min-height: 0;
}

.stats {
  display: grid;
  grid-auto-flow: column;
  grid-auto-columns: 1fr;
  gap: 6px;
  padding: 10px 6px;
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
}
.stat {
  padding: 0;
  border: 0;
  background: transparent;
  font: inherit;
  color: inherit;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 1px;
}
.stat b {
  font-size: 16px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}
.stat span {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.stat.warn b {
  color: var(--warn);
}
/* 点得动的：人员和异常 */
.stat.link {
  cursor: pointer;
  border-radius: var(--radius-mini);
}
.stat.link:hover b {
  color: var(--accent);
}
.stat.on {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.stat.on b {
  color: var(--accent);
}

.filters {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.fitem {
  display: flex;
  align-items: center;
  gap: 8px;
  height: var(--ctl-h);
  padding: 0 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  text-align: left;
}
.fitem:hover {
  background: var(--card);
  color: var(--text);
}
.fitem.on {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  border-color: color-mix(in srgb, var(--accent) 42%, transparent);
  color: var(--text);
}
.dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--text-dim);
  flex: none;
}
.fitem.on .dot {
  background: var(--accent);
}
.fitem.warn .dot {
  background: var(--warn);
}
.fitem.bad .dot {
  background: var(--danger);
}
.label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.n {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.spacer {
  flex: 1;
}

.foot {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}


/* 设置入口：左下角固定一条，整行可点 */
.set-btn {
  display: flex;
  align-items: center;
  gap: 8px;
  height: var(--ctl-h);
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--card);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  text-align: left;
  transition: background 0.14s, border-color 0.14s, color 0.14s;
}
.set-btn:hover {
  background: var(--card-hi);
  border-color: var(--border-hi);
  color: var(--text);
}
.set-btn span {
  flex: 1;
  min-width: 0;
}
.set-btn .chev {
  transform: rotate(-90deg);
  color: var(--text-dim);
}
.meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.link {
  border: 0;
  background: none;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  cursor: pointer;
  padding: 0;
}
.link:hover {
  color: var(--info);
}
</style>
