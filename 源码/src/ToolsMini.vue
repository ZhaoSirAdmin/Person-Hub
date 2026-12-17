<script setup lang="ts">
/**
 * 工具桌面小窗（照 V1.0 MiniApp.tsx）：换行替换 / 分列共用一个置顶小窗，
 * 标题条左边两个页签随时切换，右上角关闭（Esc 也能关）。
 *
 * 两个工具都保持挂载（v-show），切换页签不丢输入和结果；
 * 主界面点「桌面小窗」或按绑定好的全局热键（呼出 / 收起）都会发 tools-mini-open 切到对应页签。
 */
import { onMounted, onUnmounted, ref, watch } from 'vue'
import { listen } from '@tauri-apps/api/event'
import Icon from './components/Icon.vue'
import WindowEdges from './components/WindowEdges.vue'
import InlineHost from './components/InlineHost.vue'
import NewlineReplace from './components/tools/NewlineReplace.vue'
import ColumnSplit from './components/tools/ColumnSplit.vue'
import { hideToolsMini } from './api/modules'
import { isTauri } from './api/client'
import { inline } from './lib/inline'
import { safeWin } from './lib/win'

type MiniTool = 'newline' | 'splitter'
const TABS: { id: MiniTool; label: string }[] = [
  { id: 'newline', label: '换行替换' },
  { id: 'splitter', label: '分列' },
]
const TITLES: Record<MiniTool, string> = {
  newline: '换行替换 · 小窗',
  splitter: '分列 · 小窗',
}

const win = safeWin()
const module = ref<MiniTool>('newline')

function pick(v: unknown) {
  if (v === 'newline' || v === 'splitter') module.value = v
}

try {
  const saved = localStorage.getItem('mini:module')
  if (saved === 'newline' || saved === 'splitter') module.value = saved
} catch {
  /* 拿不到就用默认 */
}

watch(module, (v) => {
  try {
    localStorage.setItem('mini:module', v)
  } catch {
    /* ignore */
  }
  void win?.setTitle(TITLES[v]).catch(() => {})
})

async function close() {
  if (isTauri()) await hideToolsMini().catch(() => {})
}

/* 拖动标题条（按超过 4px 才算拖，页签按钮还能点） */
let armed = false
let sx = 0
let sy = 0
function onDown(e: MouseEvent) {
  if (e.button !== 0) return
  const el = e.target as HTMLElement | null
  if (el?.closest('button')) return
  armed = true
  sx = e.clientX
  sy = e.clientY
}
function onMove(e: MouseEvent) {
  if (!armed) return
  if (Math.abs(e.clientX - sx) > 4 || Math.abs(e.clientY - sy) > 4) {
    armed = false
    void win?.startDragging().catch(() => {})
  }
}
function onUp() {
  armed = false
}

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.repeat) return
  // 页面内输入框 / 确认框先吃 Esc
  if (inline.prompt || inline.confirm) return
  void close()
}

let unOpen: (() => void) | undefined
onMounted(async () => {
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  window.addEventListener('blur', onUp)
  window.addEventListener('keydown', onKey)
  void win?.setTitle(TITLES[module.value]).catch(() => {})
  if (!isTauri()) return
  unOpen = await listen<string>('tools-mini-open', (e) => pick(e.payload))
})
onUnmounted(() => {
  window.removeEventListener('mousemove', onMove)
  window.removeEventListener('mouseup', onUp)
  window.removeEventListener('blur', onUp)
  window.removeEventListener('keydown', onKey)
  unOpen?.()
})
</script>

<template>
  <div class="shell">
    <WindowEdges />
    <header class="bar" @mousedown="onDown">
      <button
        v-for="t in TABS"
        :key="t.id"
        type="button"
        class="tab"
        :class="{ on: module === t.id }"
        :title="TITLES[t.id]"
        @click="module = t.id"
      >
        {{ t.label }}
      </button>
      <div class="grow" />
      <button type="button" class="xbtn" title="关闭小窗（Esc）" aria-label="关闭小窗" @click="close">
        <Icon name="x" :size="13" />
      </button>
    </header>

    <div class="body">
      <div v-show="module === 'newline'" class="pane">
        <NewlineReplace mini />
      </div>
      <div v-show="module === 'splitter'" class="pane">
        <ColumnSplit mini />
      </div>
    </div>

    <InlineHost />
  </div>
</template>

<style scoped>
.shell {
  position: relative;
  height: 100vh;
  width: 100vw;
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-window);
  border: 1px solid var(--window-border);
  background: var(--window-layer);
  overflow: hidden;
}
.bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
  height: 32px;
  padding: 0 6px 0 8px;
  border-bottom: 1px solid var(--border);
  background: var(--panel);
  cursor: default;
}
.tab {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  white-space: nowrap;
}
.tab:hover {
  background: var(--card-hi);
  color: var(--text);
}
.tab.on {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  color: var(--text);
  font-weight: 600;
}
.grow {
  flex: 1;
}
.xbtn {
  flex: none;
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-sub);
  cursor: pointer;
}
.xbtn:hover {
  background: var(--danger, #d64545);
  color: #fff;
}
.body {
  position: relative;
  flex: 1;
  min-height: 0;
}
.pane {
  position: absolute;
  inset: 0;
}
</style>
