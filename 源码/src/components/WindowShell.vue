<script setup lang="ts">
/**
 * 独立小窗的外壳（对话框 / 设置都走这个）。
 *
 * 为什么不像以前那样是主窗口里的浮层：浮层永远出不了主窗口，拖到边上只会被裁。
 * 现在它就是一个真正的窗口，圆角、描边、自绘标题栏都跟主窗口一套皮。
 */
import { onMounted, onUnmounted } from 'vue'
import Icon from './Icon.vue'
import { safeWin } from '../lib/win'

const props = withDefaults(
  defineProps<{
    title?: string
    /** 可拖边缩放（设置窗口用；对话框尺寸是按内容算的，不给拖） */
    resizable?: boolean
    closable?: boolean
    /** 内容区要不要留白（看大图时不留，让图片占满） */
    pad?: boolean
  }>(),
  { title: '', resizable: false, closable: true, pad: true }
)
const emit = defineEmits<{ close: [] }>()

const win = safeWin()

/* 拖动：按下不动不算拖（标题栏上的按钮还能点），移动超过 4px 才真正开始拖窗口 */
let armed = false
let sx = 0
let sy = 0

function onDown(e: MouseEvent) {
  if (e.button !== 0) return
  const el = e.target as HTMLElement | null
  if (el?.closest('button, input, select, textarea, a')) return
  armed = true
  sx = e.clientX
  sy = e.clientY
}

function onMove(e: MouseEvent) {
  if (!armed) return
  if (Math.abs(e.clientX - sx) > 4 || Math.abs(e.clientY - sy) > 4) {
    armed = false
    win?.startDragging().catch(() => {})
  }
}

function onUp() {
  armed = false
}

/** Esc 收起：对话框、看大图、设置都吃这一套 */
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.closable) emit('close')
}

onMounted(() => {
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  window.addEventListener('blur', onUp)
  window.addEventListener('keydown', onKey)
})
onUnmounted(() => {
  window.removeEventListener('mousemove', onMove)
  window.removeEventListener('mouseup', onUp)
  window.removeEventListener('blur', onUp)
  window.removeEventListener('keydown', onKey)
})

/* 贴边缩放手柄：跟主窗口同一套做法（无边框窗口得自己画） */
const RESIZE_DIRS = ['N', 'S', 'E', 'W', 'NW', 'NE', 'SW', 'SE'] as const
const RESIZE_MAP: Record<string, string> = {
  N: 'North',
  S: 'South',
  E: 'East',
  W: 'West',
  NW: 'NorthWest',
  NE: 'NorthEast',
  SW: 'SouthWest',
  SE: 'SouthEast',
}

async function startResize(d: string) {
  if (!win) return
  try {
    await (
      win as unknown as { startResizeDragging: (dir: string) => Promise<void> }
    ).startResizeDragging(RESIZE_MAP[d])
  } catch {
    /* 权限或平台不支持时静默 */
  }
}
</script>

<template>
  <div class="wshell">
    <template v-if="props.resizable">
      <div
        v-for="d in RESIZE_DIRS"
        :key="d"
        class="edge-grab"
        :class="`edge-${d.toLowerCase()}`"
        @mousedown.prevent="startResize(d)"
      />
    </template>

    <header @mousedown="onDown">
      <h3 v-if="props.title" class="ttl">{{ props.title }}</h3>
      <slot name="head" />
      <div class="grow" />
      <button v-if="props.closable" class="icon-btn xbtn" title="关闭（Esc）" @click="emit('close')">
        <Icon name="x" :size="14" />
      </button>
    </header>

    <div class="wbody" :class="{ flush: !props.pad }">
      <slot />
    </div>

    <footer v-if="$slots.footer">
      <slot name="footer" />
    </footer>
  </div>
</template>

<style scoped>
.wshell {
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

header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 10px 10px 10px var(--pad);
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
header h3.ttl {
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
  white-space: nowrap;
}
.grow {
  flex: 1;
  min-width: 8px;
}
.xbtn {
  flex: none;
}

.wbody {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding: var(--pad);
  font-size: var(--fs);
}
.wbody.flush {
  padding: 0;
  overflow: hidden;
}

footer {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px var(--pad);
  border-top: 1px solid var(--border);
  background: color-mix(in srgb, var(--panel) 55%, transparent);
}

.edge-grab {
  position: absolute;
  z-index: 40;
}
.edge-n {
  top: 0;
  left: 8px;
  right: 8px;
  height: 5px;
  cursor: ns-resize;
}
.edge-s {
  bottom: 0;
  left: 8px;
  right: 8px;
  height: 5px;
  cursor: ns-resize;
}
.edge-w {
  left: 0;
  top: 8px;
  bottom: 8px;
  width: 5px;
  cursor: ew-resize;
}
.edge-e {
  right: 0;
  top: 8px;
  bottom: 8px;
  width: 5px;
  cursor: ew-resize;
}
.edge-nw {
  top: 0;
  left: 0;
  width: 8px;
  height: 8px;
  cursor: nwse-resize;
}
.edge-ne {
  top: 0;
  right: 0;
  width: 8px;
  height: 8px;
  cursor: nesw-resize;
}
.edge-sw {
  bottom: 0;
  left: 0;
  width: 8px;
  height: 8px;
  cursor: nesw-resize;
}
.edge-se {
  bottom: 0;
  right: 0;
  width: 8px;
  height: 8px;
  cursor: nwse-resize;
}
</style>
