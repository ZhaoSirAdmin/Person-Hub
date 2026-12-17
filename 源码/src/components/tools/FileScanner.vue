<script setup lang="ts">
/**
 * 文件扫描（照 V1.0 移植）：递归列出一个文件夹里的所有东西，可复制、可导出 Excel。
 *
 * 顺序跟 V1.0 / 原 Python 版一致：文件夹先于它的内容，深度优先；层级从 1 起算。
 */
import { computed, onUnmounted, ref } from 'vue'
import ToolPanel from './ToolPanel.vue'
import PathPicker from '../PathPicker.vue'
import Icon from '../Icon.vue'
import { exportScanXlsx, scanFiles, type ScanItem } from '../../api/modules'
import { errText, isTauri } from '../../api/client'
import { copyText } from '../../lib/clipboard'

const emit = defineEmits<{ toast: [string, 'ok' | 'bad' | 'info'] }>()

const dir = ref('')
const busy = ref(false)
const progress = ref(0)
const items = ref<ScanItem[]>([])
const err = ref('')
let un: (() => void) | undefined

const shown = computed(() => items.value.slice(0, 800))
const hiddenCount = computed(() => Math.max(0, items.value.length - shown.value.length))
const folderCount = computed(() => items.value.filter((i) => i.type === 'folder').length)
const fileCount = computed(() => items.value.length - folderCount.value)

/** 缩进用全角空格，导出/复制出去在 Excel 里也看得清层级 */
function indent(level: number) {
  return '\u3000'.repeat(Math.max(0, level - 1))
}

async function run() {
  if (!dir.value || busy.value) return
  busy.value = true
  err.value = ''
  progress.value = 0
  items.value = []
  try {
    if (isTauri()) {
      const { listen } = await import('@tauri-apps/api/event')
      un = await listen<number>('file-scan-progress', (e) => {
        progress.value = e.payload
      })
    }
    items.value = await scanFiles(dir.value)
    progress.value = 100
    emit('toast', `扫到 ${items.value.length} 项`, 'ok')
  } catch (e) {
    err.value = errText(e)
  } finally {
    busy.value = false
    un?.()
    un = undefined
  }
}

function tsv(): string {
  const lines = ['层级\t类型\t名称\t完整路径']
  for (const it of items.value) {
    lines.push(
      `${it.level}\t${it.type === 'folder' ? '文件夹' : '文件'}\t${indent(it.level)}${it.name}\t${it.path}`
    )
  }
  return lines.join('\r\n')
}

async function copy() {
  if (!items.value.length) return
  const ok = await copyText(tsv())
  emit('toast', ok ? '已复制到剪贴板' : '复制失败', ok ? 'ok' : 'bad')
}

async function exportXlsx() {
  if (!items.value.length) return
  try {
    const p = await exportScanXlsx(dir.value, items.value)
    emit('toast', `已导出：${p}`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

onUnmounted(() => un?.())
</script>

<template>
  <ToolPanel title="文件扫描" desc="递归列出文件夹里的所有东西，可复制 / 导出 Excel">
    <template #actions>
      <button class="btn btn-sm btn-primary" :disabled="!dir || busy" @click="run">
        <Icon name="search" :size="13" />{{ busy ? '扫描中…' : '开始扫描' }}
      </button>
      <button class="btn btn-sm" :disabled="!items.length" @click="copy">
        <Icon name="copy" :size="13" />复制
      </button>
      <button class="btn btn-sm btn-accent" :disabled="!items.length" @click="exportXlsx">
        <Icon name="download" :size="13" />导出 Excel
      </button>
    </template>

    <div class="row">
      <label class="lab">要扫描的文件夹</label>
      <PathPicker v-model="dir" kind="dir" placeholder="把文件夹拖进来，或点「选择…」" />
    </div>

    <div v-if="busy" class="bar"><i :style="{ width: progress + '%' }" /></div>
    <p v-if="err" class="msg bad">{{ err }}</p>

    <div v-if="items.length" class="stat">
      共 <b>{{ items.length }}</b> 项：文件夹 <b>{{ folderCount }}</b> 个，文件 <b>{{ fileCount }}</b> 个
    </div>

    <div v-if="items.length" class="sheet">
      <div class="hrow">
        <span class="c1">层级</span><span class="c2">类型</span><span class="c3">名称</span>
      </div>
      <div v-for="(it, i) in shown" :key="i" class="drow">
        <span class="c1">{{ it.level }}</span>
        <span class="c2">
          <Icon :name="it.type === 'folder' ? 'folder' : 'file'" :size="13" />
          {{ it.type === 'folder' ? '文件夹' : '文件' }}
        </span>
        <span class="c3" :title="it.path">{{ indent(it.level) }}{{ it.name }}</span>
      </div>
      <p v-if="hiddenCount" class="more">… 其余 {{ hiddenCount }} 项没显示，复制 / 导出会带上全部</p>
    </div>
    <div v-else-if="!busy" class="empty">选一个文件夹，点「开始扫描」</div>
  </ToolPanel>
</template>

<style scoped>
.row {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-width: 760px;
}
.lab {
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.bar {
  height: 4px;
  border-radius: 2px;
  background: var(--border);
  overflow: hidden;
}
.bar i {
  display: block;
  height: 100%;
  background: var(--accent);
  transition: width 0.15s;
}
.msg {
  font-size: var(--fs-sm);
}
.msg.bad {
  color: var(--danger);
}
.stat {
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.stat b {
  color: var(--text);
}
.sheet {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
}
.hrow,
.drow {
  display: grid;
  grid-template-columns: 56px 84px 1fr;
  gap: 10px;
  padding: 5px 10px;
  font-size: var(--fs-sm);
}
.hrow {
  position: sticky;
  top: 0;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
  color: var(--text-dim);
  font-weight: 600;
}
.drow {
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
}
.drow:hover {
  background: var(--card-hi);
}
.c1,
.c2 {
  color: var(--text-dim);
  display: flex;
  align-items: center;
  gap: 5px;
}
.c3 {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: pre;
}
.more {
  padding: 8px 10px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
</style>
