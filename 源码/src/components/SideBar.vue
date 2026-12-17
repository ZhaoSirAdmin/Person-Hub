<script setup lang="ts">
import { computed, ref } from 'vue'
import Icon from './Icon.vue'
import type { FilterKey, SideFilter, SideStat } from '../types'
import { isShareMode } from '../api/client'

/* 筛选项由主界面按设置算好后传进来（「全部人员」永远第一项） */

const props = defineProps<{
  counts: Record<string, number>
  stats: SideStat[]
  filters: SideFilter[]
  filter: FilterKey
  /** 「筛选证件」多选项（设置里勾了要显示的证件类型，带各自人数） */
  certFilters: { name: string; count: number }[]
  /** 当前勾着的证件（多选 = 同时具备） */
  certPicks: string[]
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
  'toggle-cert': [string]
  'clear-certs': []
  'update:maskId': [boolean]
  'update:miniOn': [boolean]
  openData: []
  openSettings: []
}>()

/** 「筛选证件」上方的搜索框：只过滤列表里显示哪些证件，不动已勾选的 */
const certQuery = ref('')
const certShown = computed(() => {
  const q = certQuery.value.trim().toLowerCase()
  if (!q) return props.certFilters
  return props.certFilters.filter((c) => c.name.toLowerCase().includes(q))
})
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

    <div class="certbox">
      <div class="cert-hd">
        <span>筛选证件</span>
        <button v-if="certPicks.length" type="button" class="clr" @click="emit('clear-certs')">
          清空
        </button>
      </div>
      <div v-if="!certFilters.length" class="cert-empty">在「设置 → 人员名单 → 筛选证件」里勾选要显示的证件</div>
      <template v-else>
        <div class="cert-search">
          <Icon name="search" :size="12" />
          <input v-model="certQuery" placeholder="搜索证件" spellcheck="false" />
          <button v-if="certQuery" type="button" class="cx" title="清空" @click="certQuery = ''">
            <Icon name="x" :size="10" />
          </button>
        </div>
        <div class="certlist">
          <button
            v-for="c in certShown"
            :key="c.name"
            type="button"
            class="citem"
            :class="{ on: certPicks.includes(c.name) }"
            :title="c.name"
            @click="emit('toggle-cert', c.name)"
          >
            <span class="cb"><Icon v-if="certPicks.includes(c.name)" name="check" :size="11" /></span>
            <span class="nm ellipsis">{{ c.name }}</span>
            <span class="cn">{{ c.count }}</span>
          </button>
          <div v-if="!certShown.length" class="cert-empty">没有匹配的证件</div>
        </div>
      </template>
    </div>

    <div class="foot">
      <!-- 设置入口统一在左边「功能模块」导航最底下（系统设置），这里只留版本和数据目录 -->
      <div v-if="isShareMode()" class="meta">手机端只能看和生成，改设置请到电脑上</div>
      <div class="meta">
        <span :title="`构建时间：${buildTime}`">
          v{{ version }} · {{ portable ? '便携版' : '安装版' }}
        </span>
        <button v-if="!isShareMode()" class="link" @click="emit('openData')">数据目录</button>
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

/* 筛选证件：多选复选列表，列表长了在自己里面滚，不顶掉底部设置 */
.certbox {
  display: flex;
  flex-direction: column;
  gap: 5px;
  flex: 1 1 auto;
  min-height: 0;
  padding-top: 9px;
  border-top: 1px solid var(--border);
}
.cert-hd {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 2px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.clr {
  border: 0;
  padding: 0;
  background: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  cursor: pointer;
}
.clr:hover {
  color: var(--accent);
}
.cert-empty {
  padding: 2px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.6;
}
.cert-search {
  flex: none;
  display: flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-dim);
}
.cert-search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font-size: var(--fs-sm);
}
.cert-search .cx {
  flex: none;
  display: inline-flex;
  border: 0;
  padding: 0;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
}
.cert-search .cx:hover {
  color: var(--text);
}
.certlist {
  display: flex;
  flex-direction: column;
  gap: 1px;
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding-right: 2px;
}
.citem {
  display: flex;
  align-items: center;
  gap: 7px;
  flex: none;
  min-height: 28px;
  padding: 0 6px;
  border: 1px solid transparent;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text-sub);
  font: inherit;
  font-size: var(--fs-sm);
  text-align: left;
  cursor: pointer;
}
.citem:hover {
  background: var(--card);
  color: var(--text);
}
.citem.on {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--text);
}
.cb {
  flex: none;
  width: 13px;
  height: 13px;
  border-radius: 3px;
  border: 1px solid var(--border-hi);
  background: var(--field);
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--on-accent);
}
.citem.on .cb {
  background: var(--accent);
  border-color: var(--accent);
}
.nm {
  flex: 1;
  min-width: 0;
}
.cn {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.citem.on .cn {
  color: var(--text-sub);
}

.foot {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}


/* 设置入口已挪到左边「功能模块」导航最底下（系统设置），这里不再有按钮 */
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
