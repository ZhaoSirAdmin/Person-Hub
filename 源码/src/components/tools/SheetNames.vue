<script setup lang="ts">
/**
 * 表名读取（照 V1.0 移植）：列出工作簿里所有工作表的名字，可复制、可导出 Excel。
 *
 * 纯读取，不碰用户已打开的 Excel / WPS。
 */
import { ref } from 'vue'
import ToolPanel from './ToolPanel.vue'
import PathPicker from '../PathPicker.vue'
import Icon from '../Icon.vue'
import { exportSheetNamesXlsx, readSheetNames } from '../../api/modules'
import { errText } from '../../api/client'
import { copyText } from '../../lib/clipboard'
import { dirOf } from '../../lib/drop'

const emit = defineEmits<{ toast: [string, 'ok' | 'bad' | 'info'] }>()

const file = ref('')
const busy = ref(false)
const names = ref<string[]>([])
const shown = ref('')
const tsv = ref('')
const err = ref('')

async function run() {
  if (!file.value || busy.value) return
  busy.value = true
  err.value = ''
  try {
    const r = await readSheetNames(file.value)
    names.value = r.results
    shown.value = r.shown
    tsv.value = r.tsv
    emit('toast', `读到 ${r.results.length} 个工作表`, 'ok')
  } catch (e) {
    names.value = []
    shown.value = ''
    tsv.value = ''
    err.value = errText(e)
  } finally {
    busy.value = false
  }
}

async function copy() {
  if (!tsv.value) return
  const ok = await copyText(tsv.value)
  emit('toast', ok ? '已复制到剪贴板' : '复制失败', ok ? 'ok' : 'bad')
}

async function exportXlsx() {
  if (!names.value.length) return
  // 存在工作簿所在的文件夹里
  const dir = dirOf(file.value)
  try {
    const p = await exportSheetNamesXlsx(dir, names.value)
    emit('toast', `已导出：${p}`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}
</script>

<template>
  <ToolPanel title="表名读取" desc="列出工作簿里所有工作表的名字，可复制 / 导出 Excel">
    <template #actions>
      <button class="btn btn-sm btn-primary" :disabled="!file || busy" @click="run">
        <Icon name="search" :size="13" />{{ busy ? '读取中…' : '读取' }}
      </button>
      <button class="btn btn-sm" :disabled="!tsv" @click="copy">
        <Icon name="copy" :size="13" />复制
      </button>
      <button class="btn btn-sm btn-accent" :disabled="!names.length" @click="exportXlsx">
        <Icon name="download" :size="13" />导出 Excel
      </button>
    </template>

    <div class="row">
      <label class="lab">工作簿（.xlsx / .xls / .xlsm）</label>
      <PathPicker
        v-model="file"
        kind="file"
        :exts="['xlsx', 'xls', 'xlsm']"
        placeholder="把表格拖进来，或点「选择…」"
      />
    </div>

    <p v-if="err" class="msg bad">{{ err }}</p>

    <textarea v-if="shown" class="input area" readonly :value="shown" />
    <div v-else-if="!busy" class="empty">选一个表格，点「读取」</div>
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
