<script setup lang="ts">
/**
 * 无边框小窗的贴边缩放手柄（设置窗 / 对话框 / 工具小窗共用一套做法）。
 * 从 WindowShell.vue 里抽出来，小窗外壳也能直接挂。
 */
import { safeWin } from '../lib/win'

const win = safeWin()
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
  <div
    v-for="d in RESIZE_DIRS"
    :key="d"
    class="edge-grab"
    :class="`edge-${d.toLowerCase()}`"
    @mousedown.prevent="startResize(d)"
  />
</template>

<style scoped>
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
