<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import Icon from './Icon.vue'
import { safeWin } from '../lib/win'

const props = defineProps<{ title: string; subtitle?: string; maximized?: boolean }>()
const emit = defineEmits<{ close: []; minimize: [] }>()

const win = safeWin()

/** 置顶（照 V1.0 标题栏那颗图钉）：开着就一直压在别的窗口上面 */
const pinned = ref(false)
async function togglePin() {
  if (!win) return
  const next = !pinned.value
  try {
    await win.setAlwaysOnTop(next)
    pinned.value = next
  } catch {
    /* 权限或平台不支持时静默，按钮保持原样 */
  }
}

// 拖动：按下不动就不算拖（这样双击还能最大化）；移动超过 4px 才真正开始拖窗口
let armed = false
let moved = false
let sx = 0
let sy = 0

function onDown(e: MouseEvent) {
  if (e.button !== 0) return
  if (props.maximized) return
  const el = e.target as HTMLElement | null
  if (el?.closest('button')) return
  armed = true
  moved = false
  sx = e.clientX
  sy = e.clientY
}

function onMove(e: MouseEvent) {
  if (!armed) return
  if (Math.abs(e.clientX - sx) > 4 || Math.abs(e.clientY - sy) > 4) {
    armed = false
    moved = true
    win?.startDragging().catch(() => {})
  }
}

function onUp() {
  armed = false
}

function dblclick() {
  if (moved) return
  void win?.toggleMaximize()
}

function minimize() {
  // 先通知主界面：最小化等于「收起来」，列表的搜索与筛选要清掉
  emit('minimize')
  void win?.minimize()
}
function maximize() {
  void win?.toggleMaximize()
}
function close() {
  emit('close')
}

onMounted(() => {
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  window.addEventListener('blur', onUp)
})
onUnmounted(() => {
  window.removeEventListener('mousemove', onMove)
  window.removeEventListener('mouseup', onUp)
  window.removeEventListener('blur', onUp)
})
</script>

<template>
  <div class="titlebar" @mousedown="onDown" @dblclick="dblclick">
    <div class="brand">
      <span class="mark"><Icon name="idcard" :size="14" /></span>
      <span class="name">{{ title }}</span>
    </div>
    <div class="path ellipsis">
      {{ subtitle || '未选择名单目录' }}
    </div>
    <div class="btns">
      <button
        class="wc"
        :class="{ on: pinned }"
        :title="pinned ? '取消置顶' : '置顶'"
        aria-label="置顶"
        @click="togglePin"
      >
        <Icon name="pin" :size="12" />
      </button>
      <button class="wc" title="最小化" aria-label="最小化" @click="minimize">
        <svg viewBox="0 0 12 12"><line x1="2.5" y1="6" x2="9.5" y2="6" /></svg>
      </button>
      <button class="wc" title="最大化 / 还原" aria-label="最大化 / 还原" @click="maximize">
        <svg viewBox="0 0 12 12"><rect x="2.5" y="2.5" width="7" height="7" rx="1" /></svg>
      </button>
      <button class="wc wc-close" title="关闭" aria-label="关闭" @click="close">
        <svg viewBox="0 0 12 12">
          <line x1="3" y1="3" x2="9" y2="9" />
          <line x1="9" y1="3" x2="3" y2="9" />
        </svg>
      </button>
    </div>
  </div>
</template>

<style scoped>
.titlebar {
  height: var(--titlebar-h);
  flex: none;
  cursor: default;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 8px 0 12px;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
}

.brand {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}
.mark {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border-radius: var(--radius-mini);
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  color: var(--accent);
}
.name {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text);
  letter-spacing: 0.2px;
}

.path {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  text-align: center;
  padding: 0 8px;
}

.btns {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: none;
}
.wc {
  width: var(--wc-size);
  height: var(--wc-size);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: transparent;
  display: grid;
  place-items: center;
  padding: 0;
  cursor: pointer;
  transition: background 0.14s, border-color 0.14s;
}
.wc svg {
  width: 12px;
  height: 12px;
  stroke: var(--text-sub);
  stroke-width: 1.4;
  fill: none;
  stroke-linecap: round;
}
.wc:hover {
  background: var(--card-hi);
  border-color: var(--border-hi);
}
.wc:hover svg {
  stroke: var(--text);
}
/* 置顶开着：图钉亮成强调色，一眼看得出来现在压着别的窗口 */
.wc.on {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  background: color-mix(in srgb, var(--accent) 16%, transparent);
}
.wc.on svg {
  stroke: var(--accent);
}
.wc-close:hover {
  background: var(--danger);
  border-color: var(--danger);
}
.wc-close:hover svg {
  stroke: var(--text);
}
</style>
