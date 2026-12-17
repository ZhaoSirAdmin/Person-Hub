<script setup lang="ts">
/**
 * 文件夹创建（照 V1.0 移植）：Excel 导入 / 缩进树手填两种方式，批量建目录。
 *
 * 结构是「一行一条路径」：A 列 = 第 1 级，B 列 = 第 2 级……；手填时用行首缩进表示层级。
 * 后端会把每行的所有前缀去重，所以同一个上级出现多次也只会建一个文件夹。
 */
import { computed, onMounted, ref } from 'vue'
import { save } from '@tauri-apps/plugin-dialog'
import ToolPanel from './ToolPanel.vue'
import PathPicker from '../PathPicker.vue'
import Icon from '../Icon.vue'
import {
  createFolders,
  exportTreeXlsx,
  loadFolderTemplates,
  readFolderExcel,
  readTreeXlsx,
  saveFolderTemplates,
} from '../../api/modules'
import { errText, isTauri } from '../../api/client'

const emit = defineEmits<{ toast: [string, 'ok' | 'bad' | 'info'] }>()

const base = ref('')
const text = ref('')
const startRow = ref(1)
const busy = ref(false)
const outcome = ref<{ ok: boolean; message: string; lines: string[] } | null>(null)
const err = ref('')

const templates = ref<Record<string, string>>({})
const tplName = ref('')

/** 行首缩进宽度：Tab 算 4，半角空格 1，全角空格 2 */
function indentWidth(line: string): number {
  let w = 0
  for (const ch of line) {
    if (ch === '\t') w += 4
    else if (ch === ' ') w += 1
    else if (ch === '\u3000') w += 2
    else break
  }
  return w
}

/**
 * 缩进树 → 一行一条路径。
 * 层级按缩进宽度排（越宽越深），跳级自动贴到最近的一级。
 */
function parseTreeText(src: string): string[][] {
  const rows: { w: number; name: string }[] = []
  for (const raw of src.replace(/\r\n?/g, '\n').split('\n')) {
    const name = raw.trim()
    if (!name) continue
    rows.push({ w: indentWidth(raw), name })
  }
  // 出现过几种缩进宽度 → 对应第几级
  const widths = [...new Set(rows.map((r) => r.w))].sort((a, b) => a - b)
  const stack: string[] = []
  const out: string[][] = []
  for (const r of rows) {
    const depth = widths.indexOf(r.w)
    stack.length = Math.min(stack.length, depth)
    stack[depth] = r.name
    out.push(stack.slice(0, depth + 1))
  }
  return out
}

/** 两列（层级 / 名称）→ 缩进树文本 */
function rowsToTree(rows: { level: string; name: string }[]): string {
  const lines: string[] = []
  let prev = 1
  for (const r of rows) {
    const n = Number(String(r.level).trim())
    const level = Number.isInteger(n) && n > 0 ? n : prev
    lines.push('    '.repeat(level - 1) + r.name)
    prev = level
  }
  return lines.join('\n')
}

/** 目录树坐标（给「导出 Excel」用） */
const treeRows = computed(() => {
  const seen = new Set<string>()
  const out: { level: number; name: string }[] = []
  for (const row of parseTreeText(text.value)) {
    for (let i = 0; i < row.length; i++) {
      const path = row.slice(0, i + 1).join('\\')
      if (seen.has(path)) continue
      seen.add(path)
      out.push({ level: i + 1, name: row[i] })
    }
  }
  return out
})

const lineCount = computed(() => text.value.split('\n').filter((l) => l.trim()).length)

async function run(dryRun: boolean) {
  if (!base.value || busy.value) return
  const structure = parseTreeText(text.value)
  if (!structure.length) {
    err.value = '先在上面填目录结构'
    return
  }
  busy.value = true
  err.value = ''
  try {
    outcome.value = await createFolders(base.value, structure, dryRun)
    if (!dryRun) emit('toast', outcome.value.message, outcome.value.ok ? 'ok' : 'bad')
  } catch (e) {
    err.value = errText(e)
  } finally {
    busy.value = false
  }
}

async function importExcel() {
  if (!isTauri()) return
  const { open } = await import('@tauri-apps/plugin-dialog')
  const p = await open({ multiple: false, filters: [{ name: '表格', extensions: ['xlsx'] }] })
  if (typeof p !== 'string') return
  busy.value = true
  err.value = ''
  try {
    const structure = await readFolderExcel(p, Math.max(1, startRow.value))
    // 扁平化成缩进树填回输入框，用户能看见也能改
    text.value = structure
      .map((row) => row.filter(Boolean).map((n, i) => '    '.repeat(i) + n).join('\n'))
      .join('\n')
    outcome.value = null
    emit('toast', `读到 ${structure.length} 行`, 'ok')
  } catch (e) {
    err.value = errText(e)
  } finally {
    busy.value = false
  }
}

async function importTreeXlsx() {
  if (!isTauri()) return
  const { open } = await import('@tauri-apps/plugin-dialog')
  const p = await open({ multiple: false, filters: [{ name: '表格', extensions: ['xlsx'] }] })
  if (typeof p !== 'string') return
  busy.value = true
  err.value = ''
  try {
    const r = await readTreeXlsx(p)
    text.value = r.singleText ?? rowsToTree(r.rows)
    outcome.value = null
    emit(
      'toast',
      r.skipped ? `已导入（跳过 ${r.skipped} 行只有层级没名称的）` : '已导入',
      'ok'
    )
  } catch (e) {
    err.value = errText(e)
  } finally {
    busy.value = false
  }
}

async function exportXlsx() {
  if (!treeRows.value.length) return
  let path = ''
  if (isTauri()) {
    const p = await save({
      defaultPath: '目录树.xlsx',
      filters: [{ name: '表格', extensions: ['xlsx'] }],
    })
    if (typeof p !== 'string') return
    path = p
  } else {
    path = 'D:\\示例\\目录树.xlsx'
  }
  try {
    await exportTreeXlsx(path, treeRows.value)
    emit('toast', `已导出：${path}`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

/* ------------------------------ 模板 ------------------------------ */

onMounted(async () => {
  try {
    templates.value = await loadFolderTemplates()
  } catch {
    templates.value = {}
  }
})

const tplNames = computed(() => Object.keys(templates.value))

async function saveTpl() {
  const name = tplName.value.trim()
  if (!name) {
    emit('toast', '先给模板起个名字', 'info')
    return
  }
  const next = { ...templates.value, [name]: text.value }
  try {
    await saveFolderTemplates(next)
    templates.value = next
    tplName.value = ''
    emit('toast', `模板「${name}」已保存`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

async function delTpl(name: string) {
  const next = { ...templates.value }
  delete next[name]
  try {
    await saveFolderTemplates(next)
    templates.value = next
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

function useTpl(name: string) {
  text.value = templates.value[name] ?? ''
  outcome.value = null
}
</script>

<template>
  <ToolPanel title="文件夹创建" desc="照 Excel 或缩进树批量建目录，先预览再动手">
    <template #actions>
      <button class="btn btn-sm" :disabled="!text.trim() || busy" @click="run(true)">
        <Icon name="eye" :size="13" />预览
      </button>
      <button
        class="btn btn-sm btn-primary"
        :disabled="!base || !text.trim() || busy"
        @click="run(false)"
      >
        <Icon name="plus" :size="13" />创建
      </button>
    </template>

    <div class="grid">
      <div class="col">
        <label class="lab">建到哪里</label>
        <PathPicker v-model="base" kind="dir" placeholder="把目标文件夹拖进来，或点「选择…」" />

        <label class="lab">目录结构（行首缩进 = 层级）</label>
        <textarea
          v-model="text"
          class="input area"
          placeholder="文件&#10;    输入&#10;        123&#10;    输出&#10;输出&#10;    123"
        />
        <div class="meta">
          <span>{{ lineCount }} 行</span>
          <span class="grow" />
          <label class="inline">
            Excel 从第
            <input v-model.number="startRow" type="number" min="1" class="input num" />行读
          </label>
          <button class="btn btn-sm" :disabled="busy" @click="importExcel">
            <Icon name="upload" :size="13" />导入结构
          </button>
          <button class="btn btn-sm" :disabled="busy" @click="importTreeXlsx">
            <Icon name="upload" :size="13" />导入目录树
          </button>
          <button class="btn btn-sm" :disabled="!treeRows.length" @click="exportXlsx">
            <Icon name="download" :size="13" />导出目录树
          </button>
        </div>

        <div class="tpl">
          <input v-model="tplName" class="input" placeholder="模板名" />
          <button class="btn btn-sm" :disabled="!text.trim()" @click="saveTpl">存成模板</button>
        </div>
        <div v-if="tplNames.length" class="chips">
          <span v-for="n in tplNames" :key="n" class="chip">
            <button class="link" @click="useTpl(n)">{{ n }}</button>
            <button class="x" title="删掉这个模板" @click="delTpl(n)">
              <Icon name="x" :size="11" />
            </button>
          </span>
        </div>
      </div>

      <div class="col">
        <label class="lab">结果</label>
        <p v-if="err" class="msg bad">{{ err }}</p>
        <div v-if="outcome" class="result">
          <p class="head" :class="{ bad: !outcome.ok }">{{ outcome.message }}</p>
          <pre class="lines">{{ outcome.lines.join('\n') }}</pre>
        </div>
        <div v-else class="empty">点「预览」先看一眼会建哪些文件夹</div>
      </div>
    </div>
  </ToolPanel>
</template>

<style scoped>
.grid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
  gap: 16px;
}
.col {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-height: 0;
  min-width: 0;
}
.lab {
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.area {
  flex: 1;
  min-height: 180px;
  resize: none;
  font-family: var(--mono, Consolas, monospace);
  font-size: var(--fs-sm);
  line-height: 1.6;
  white-space: pre;
  overflow: auto;
}
.meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.grow {
  flex: 1;
}
.inline {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.num {
  width: 56px;
  height: 26px;
  padding: 0 6px;
}
.tpl {
  display: flex;
  gap: 8px;
}
.tpl .input {
  flex: 1;
  height: 28px;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 4px 2px 8px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--card);
  font-size: var(--fs-sm);
}
.link {
  border: 0;
  background: none;
  color: var(--text-sub);
  font-size: inherit;
  cursor: pointer;
}
.link:hover {
  color: var(--text);
}
.x {
  display: grid;
  place-items: center;
  width: 16px;
  height: 16px;
  border: 0;
  border-radius: 50%;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
}
.x:hover {
  background: var(--card-hi);
  color: var(--danger);
}
.msg {
  font-size: var(--fs-sm);
}
.msg.bad,
.head.bad {
  color: var(--danger);
}
.result {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
  padding: 10px;
}
.head {
  font-size: var(--fs-sm);
  font-weight: 600;
}
.lines {
  flex: 1;
  min-height: 0;
  margin: 0;
  overflow: auto;
  font-family: var(--mono, Consolas, monospace);
  font-size: var(--fs-sm);
  line-height: 1.6;
  color: var(--text-sub);
  white-space: pre;
}
.empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
</style>
