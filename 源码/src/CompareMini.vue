<script setup lang="ts">
/**
 * 列对比小窗（照 V1.0 模块小窗 ModuleWindow）：独立置顶小窗，默认不进任务栏，
 * 可以拖到桌面任何地方；右上角图钉切换置顶，× 或 Esc 收起（不销毁，下次打开还在）。
 */
import { onMounted, onUnmounted, ref } from 'vue'
import Icon from './components/Icon.vue'
import WindowEdges from './components/WindowEdges.vue'
import InlineHost from './components/InlineHost.vue'
import ColumnCompare from './components/tools/ColumnCompare.vue'
import { hideCompareMini } from './api/modules'
import { isTauri } from './api/client'
import { inline } from './lib/inline'
import { safeWin } from './lib/win'

const win = safeWin()
const pinned = ref(true)

async function togglePin() {
  if (!win) return
  const next = !pinned.value
  try {
    await win.setAlwaysOnTop(next)
    pinned.value = next
  } catch {
    /* 不支持就保持原样 */
  }
}

async function close() {
  if (isTauri()) await hideCompareMini().catch(() => {})
}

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
  if (inline.prompt || inline.confirm) return
  void close()
}

onMounted(() => {
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  window.addEventListener('blur', onUp)
  window.addEventListener('keydown', onKey)
  // 创建时已带置顶，这里再显式设一次，避免个别系统上窗口创建参数没生效
  void win?.setAlwaysOnTop(true).catch(() => {})
})
onUnmounted(() => {
  window.removeEventListener('mousemove', onMove)
  window.removeEventListener('mouseup', onUp)
  window.removeEventListener('blur', onUp)
  window.removeEventListener('keydown', onKey)
})
</script>

<template>
  <div class="shell">
    <WindowEdges />
    <header class="bar" @mousedown="onDown">
      <span class="ttl">列对比</span>
      <span class="badge">小窗</span>
      <div class="grow" />
      <button
        type="button"
        class="icon-btn"
        :class="{ pinned }"
        :title="pinned ? '取消置顶' : '置顶'"
        aria-label="置顶"
        @click="togglePin"
      >
        <Icon name="pin" :size="13" />
      </button>
      <button
        type="button"
        class="icon-btn xbtn"
        title="关闭小窗（Esc）"
        aria-label="关闭小窗"
        @click="close"
      >
        <Icon name="x" :size="13" />
      </button>
    </header>

    <div class="body">
      <ColumnCompare mini />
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
  gap: 8px;
  height: 32px;
  padding: 0 6px 0 12px;
  border-bottom: 1px solid var(--border);
  background: var(--panel);
  cursor: default;
}
.ttl {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text);
  white-space: nowrap;
}
.badge {
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
  font-size: 11px;
  line-height: 1.5;
}
.grow {
  flex: 1;
}
.icon-btn {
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
.icon-btn:hover {
  background: var(--card-hi);
  color: var(--text);
}
.icon-btn.pinned {
  color: var(--accent);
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
</style>
