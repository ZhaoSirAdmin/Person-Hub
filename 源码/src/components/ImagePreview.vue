<script setup lang="ts">
/**
 * 看大图：独立窗口（原来是主窗口里的一层浮层，拖不出窗口）。
 *
 * 缩放：滚轮缩放、双击在「适应窗口 / 200%」之间切、
 * 放大后按住拖可以平移，标题栏有 −/百分比/+/适应 四个控件。
 */
import { computed, onMounted, ref } from 'vue'
import WindowShell from './WindowShell.vue'
import Icon from './Icon.vue'
import type { Cert } from '../types'
import { openPath, readImage } from '../api/sys'

const props = defineProps<{ cert: Cert }>()
const emit = defineEmits<{ close: [] }>()

const src = ref('')
const err = ref('')

/** 1 = 适应窗口；>1 放大，<1 缩小 */
const zoom = ref(1)
const MIN = 0.2
const MAX = 8
/** 放大后平移的偏移（CSS 像素） */
const panX = ref(0)
const panY = ref(0)
const dragging = ref(false)

const scaleText = computed(() => `${Math.round(zoom.value * 100)}%`)

function clamp(v: number) {
  return Math.min(MAX, Math.max(MIN, v))
}

/** 回到「适应窗口」时把平移也清零 */
function setZoom(next: number) {
  const z = clamp(next)
  zoom.value = z
  if (Math.abs(z - 1) < 0.01) {
    zoom.value = 1
    panX.value = 0
    panY.value = 0
  }
}

function zoomBy(step: number) {
  setZoom(zoom.value * step)
}

function reset() {
  setZoom(1)
}

/** 双击：不是 100% 就回适应，已经适应就放大到 200% */
function toggleFit() {
  if (Math.abs(zoom.value - 1) < 0.01) setZoom(2)
  else setZoom(1)
}

function onWheel(e: WheelEvent) {
  e.preventDefault()
  zoomBy(e.deltaY > 0 ? 1 / 1.12 : 1.12)
}

/** 拖拽平移：只有放大之后才有意义 */
let startX = 0
let startY = 0
let baseX = 0
let baseY = 0

function onDown(e: MouseEvent) {
  if (zoom.value <= 1) return
  dragging.value = true
  startX = e.clientX
  startY = e.clientY
  baseX = panX.value
  baseY = panY.value
}

function onMove(e: MouseEvent) {
  if (!dragging.value) return
  panX.value = baseX + (e.clientX - startX)
  panY.value = baseY + (e.clientY - startY)
}

function onUp() {
  dragging.value = false
}

onMounted(async () => {
  try {
    // 缩放到 2400px 再看细节，原来 1600 放大就糊
    const d = await readImage(props.cert.path, 2400)
    src.value = d.dataUrl
  } catch {
    err.value = '这张图读不出来，可能已被移动或损坏'
  }
})
</script>

<template>
  <WindowShell :pad="false" @close="emit('close')">
    <template #head>
      <span class="t">{{ cert.certType }}</span>
      <span class="f mono ellipsis" :title="cert.fileName">{{ cert.fileName }}</span>
      <div class="grow" />
      <div class="zoombar">
        <button class="icon-btn" title="缩小（滚轮也行）" @click="zoomBy(1 / 1.25)">
          <Icon name="minus" :size="14" />
        </button>
        <button class="pct" title="回到适应窗口" @click="reset()">{{ scaleText }}</button>
        <button class="icon-btn" title="放大（滚轮也行）" @click="zoomBy(1.25)">
          <Icon name="plus" :size="14" />
        </button>
        <button class="btn btn-sm btn-ghost" title="适应窗口" @click="reset()">适应</button>
      </div>
      <button class="btn btn-sm" @click="openPath(cert.path)">
        <Icon name="external" :size="13" />打开原文件
      </button>
    </template>

    <div
      class="canvas"
      :class="{ grab: zoom > 1, grabbing: dragging }"
      @wheel="onWheel"
      @dblclick="toggleFit"
      @mousedown="onDown"
      @mousemove="onMove"
      @mouseup="onUp"
      @mouseleave="onUp"
    >
      <img
        v-if="src"
        :src="src"
        :alt="cert.certType"
        :style="{ transform: `translate(${panX}px, ${panY}px) scale(${zoom})` }"
        draggable="false"
      />
      <div v-else class="ph">
        <Icon :name="err ? 'alert' : 'image'" :size="22" />
        <span>{{ err || '读取中…' }}</span>
      </div>
      <span v-if="zoom > 1" class="tip">滚轮缩放 · 按住拖动 · 双击回到适应</span>
    </div>
  </WindowShell>
</template>

<style scoped>
.t {
  font-size: var(--fs);
  font-weight: 600;
  flex: none;
  color: var(--text);
}
.f {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  min-width: 0;
  max-width: 32%;
}
.grow {
  flex: 1;
  min-width: 8px;
}
.zoombar {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: color-mix(in srgb, var(--card) 60%, transparent);
}
.zoombar .icon-btn {
  width: 24px;
  height: 24px;
}
.pct {
  min-width: 46px;
  height: 24px;
  padding: 0 4px;
  border: 0;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}
.pct:hover {
  background: var(--card-hi);
  color: var(--text);
}

.canvas {
  position: relative;
  height: 100%;
  display: grid;
  place-items: center;
  background: var(--bg);
  padding: 12px;
  overflow: hidden;
}
.canvas.grab {
  cursor: grab;
}
.canvas.grabbing {
  cursor: grabbing;
}
.canvas img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
  border-radius: var(--radius-ctl);
  transition: transform 0.08s ease-out;
  will-change: transform;
  -webkit-user-drag: none;
}
.canvas.grabbing img {
  transition: none;
}
/* 放大后不再被容器框住，允许超出画布拖动 */
.canvas.grab img {
  max-width: none;
  max-height: none;
}
.tip {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 4px 10px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--card) 84%, transparent);
  color: var(--text-dim);
  font-size: var(--fs-sm);
  pointer-events: none;
}
.ph {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  color: var(--text-dim);
}
</style>
