<script setup lang="ts">
/**
 * 大纲读取（照 V1.0 移植）：读 .docx 的标题层级 / .pdf 的书签树。
 *
 * 纯解析，不启动也不关闭用户的 Word / WPS。
 */
import { onUnmounted, ref } from 'vue'
import ToolPanel from './ToolPanel.vue'
import PathPicker from '../PathPicker.vue'
import Icon from '../Icon.vue'
import { exportOutlineXlsx, readOutline, type OutlineItem } from '../../api/modules'
import { errText, isTauri } from '../../api/client'
import { copyText } from '../../lib/clipboard'
import { dirOf } from '../../lib/drop'

const emit = defineEmits<{ toast: [string, 'ok' | 'bad' | 'info'] }>()

const file = ref('')
const busy = ref(false)
const progress = ref(0)
const items = ref<OutlineItem[]>([])
const shown = ref('')
const tsv = ref('')
const err = ref('')
let un: (() => void) | undefined

async function run() {
  if (!file.value || busy.value) return
  busy.value = true
  err.value = ''
  progress.value = 0
  try {
    if (isTauri()) {
      const { listen } = await import('@tauri-apps/api/event')
      un = await listen<number>('outline-progress', (e) => {
        progress.value = e.payload
      })
    }
    const r = await readOutline(file.value)
    items.value = r.results
    shown.value = r.shown
    tsv.value = r.tsv
    progress.value = 100
    emit('toast', `读到 ${r.results.length} 条大纲`, 'ok')
  } catch (e) {
    items.value = []
    shown.value = ''
    tsv.value = ''
    err.value = errText(e)
  } finally {
    busy.value = false
    un?.()
    un = undefined
  }
}

async function copy() {
  if (!tsv.value) return
  const ok = await copyText(tsv.value)
  emit('toast', ok ? '已复制到剪贴板' : '复制失败', ok ? 'ok' : 'bad')
}

async function exportXlsx() {
  if (!items.value.length) return
  try {
    const p = await exportOutlineXlsx(dirOf(file.value), items.value)
    emit('toast', `已导出：${p}`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

onUnmounted(() => un?.())
</script>

<template>
  <ToolPanel title="大纲读取" desc="读 Word 的标题层级 / PDF 的书签，可复制 / 导出 Excel">
    <template #actions>
      <button class="btn btn-sm btn-primary" :disabled="!file || busy" @click="run">
        <Icon name="search" :size="13" />{{ busy ? '读取中…' : '读取' }}
      </button>
      <button class="btn btn-sm" :disabled="!tsv" @click="copy">
        <Icon name="copy" :size="13" />复制
      </button>
      <button class="btn btn-sm btn-accent" :disabled="!items.length" @click="exportXlsx">
        <Icon name="download" :size="13" />导出 Excel
      </button>
    </template>

    <div class="row">
      <label class="lab">文档（.docx / .pdf）</label>
      <PathPicker
        v-model="file"
        kind="file"
        :exts="['docx', 'pdf']"
        placeholder="把文档拖进来，或点「选择…」"
      />
    </div>

    <div v-if="busy" class="bar"><i :style="{ width: progress + '%' }" /></div>
    <p v-if="err" class="msg bad">{{ err }}</p>

    <textarea v-if="shown" class="input area" readonly :value="shown" />
    <div v-else-if="!busy" class="empty">选一个文档，点「读取」</div>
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
.area {
  flex: 1;
  min-height: 200px;
  resize: none;
  font-family: var(--mono, Consolas, monospace);
  font-size: var(--fs-sm);
  line-height: 1.6;
  white-space: pre;
  overflow: auto;
}
.empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
</style>
