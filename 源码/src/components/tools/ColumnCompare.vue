<script setup lang="ts">
/**
 * 列对比（照 V1.0 ColumnComparator.tsx 移植）：
 * 两组文本 / 两个 Excel 文件的列，查相同或查不同（Excel 模式可指定对比基准）。
 *
 * 纯读取 + 前端计算，不改原文件；结果可复制、可导出 Excel。
 * 在独立小窗（compare-mini）里也复用这一页，:mini="true" 时收掉标题栏和「小窗」按钮。
 */
import { ref } from 'vue'
import { save } from '@tauri-apps/plugin-dialog'
import ToolPanel from './ToolPanel.vue'
import PathPicker from '../PathPicker.vue'
import Icon from '../Icon.vue'
import {
  exportRowsXlsx,
  openCompareMini,
  readExcelColumn,
  readExcelColumns,
  type ColumnOption,
} from '../../api/modules'
import { errText, isShareMode, isTauri } from '../../api/client'
import { copyText } from '../../lib/clipboard'
import { tip } from '../../lib/inline'

const props = defineProps<{ mini?: boolean }>()

type Mode = 'text' | 'excel'
type CompareKind = 'same' | 'different'
type Baseline = 'file1' | 'file2' | 'both'
type Side = { path: string; options: ColumnOption[]; col: number | null; loading: boolean }

const mode = ref<Mode>('text')
const kind = ref<CompareKind>('same')
const baseline = ref<Baseline>('file1')

const text1 = ref('')
const text2 = ref('')

const f1 = ref<Side>({ path: '', options: [], col: null, loading: false })
const f2 = ref<Side>({ path: '', options: [], col: null, loading: false })

const header = ref('对比结果')
const rows = ref<string[][]>([])
const copied = ref(false)
const busy = ref(false)

function diffSets(
  listA: string[],
  listB: string[],
  cmp: CompareKind,
  base: Baseline,
  onlyALabel: string,
  onlyBLabel: string
): string[] {
  const setA = new Set(listA)
  const setB = new Set(listB)
  if (cmp === 'same') return [...setA].filter((x) => setB.has(x))
  const onlyA = [...setA].filter((x) => !setB.has(x))
  const onlyB = [...setB].filter((x) => !setA.has(x))
  if (base === 'file1') return onlyA
  if (base === 'file2') return onlyB
  return [
    ...onlyA.map((x) => `${onlyALabel}: ${x}`),
    ...onlyB.map((x) => `${onlyBLabel}: ${x}`),
  ]
}

/** 读 Excel 首行列选项；失败给提示并返回空（同 V1.0 loadColumns） */
async function loadColumns(path: string): Promise<ColumnOption[]> {
  try {
    const list = await readExcelColumns(path)
    return Array.isArray(list) ? list : []
  } catch (e) {
    tip('文件读取错误', `无法读取 Excel 文件：${errText(e)}`, 'warn')
    return []
  }
}

function setCol(num: 1 | 2, v: string) {
  const target = num === 1 ? f1 : f2
  target.value = { ...target.value, col: v === '' ? null : Number(v) }
}

async function pickFile(num: 1 | 2, path: string) {
  const s = num === 1 ? f1 : f2
  s.value = { ...s.value, path, loading: true }
  const options = await loadColumns(path)
  const next: Side = { path, options, col: options[0]?.index ?? null, loading: false }
  if (num === 1) f1.value = next
  else f2.value = next
}

function showResult(list: string[], useDiffHeader: boolean) {
  header.value = useDiffHeader ? '差异详情' : '对比结果'
  rows.value = list.map((x) => [x])
}

function compareText() {
  if (!text1.value.trim() || !text2.value.trim()) {
    tip('提示', '请在两个输入框中都输入数据', 'warn')
    return
  }
  const data1 = text1.value
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean)
  const data2 = text2.value
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean)
  if (data1.length === 0 || data2.length === 0) {
    tip('提示', '没有有效的数据', 'warn')
    return
  }
  // 文本模式没有「对比基准」选项，固定按第一组算，别沿用 Excel 模式选过的值
  const list = diffSets(data1, data2, kind.value, 'file1', '第一组独有', '第二组独有')
  if (list.length === 0) {
    header.value = '对比结果'
    rows.value = []
    tip(
      '提示',
      `没有找到符合条件的数据\n\n调试信息:\n第一组有效数据: ${data1.length}条\n第二组有效数据: ${data2.length}条`
    )
    return
  }
  showResult(list, false)
}

async function compareExcel() {
  if (!f1.value.path || !f2.value.path) {
    tip('提示', '请选择两个 Excel 文件', 'warn')
    return
  }
  if (f1.value.options.length === 0 || f2.value.options.length === 0) {
    tip('提示', '请选择要对比的列', 'warn')
    return
  }
  if (f1.value.col == null || f2.value.col == null) {
    tip('提示', '请选择有效的列', 'warn')
    return
  }
  busy.value = true
  try {
    const [data1, data2] = await Promise.all([
      readExcelColumn(f1.value.path, f1.value.col),
      readExcelColumn(f2.value.path, f2.value.col),
    ])
    const clean1 = (data1 ?? []).map((s) => s.trim()).filter(Boolean)
    const clean2 = (data2 ?? []).map((s) => s.trim()).filter(Boolean)
    const list = diffSets(clean1, clean2, kind.value, baseline.value, '文件1独有', '文件2独有')
    if (list.length === 0) {
      // 结果为空时把上一次的结果清掉，免得复制/导出拿到旧数据
      header.value = '对比结果'
      rows.value = []
      tip(
        '提示',
        `没有找到符合条件的数据\n\n调试信息:\n文件1有效数据: ${clean1.length}条\n文件2有效数据: ${clean2.length}条\n\n请确认:\n1. 选择了正确的列进行对比\n2. 两个文件的数据格式一致`
      )
      return
    }
    showResult(list, baseline.value === 'both' && kind.value === 'different')
  } catch (e) {
    tip('对比错误', `对比过程中出错：${errText(e)}`, 'warn')
  } finally {
    busy.value = false
  }
}

function runCompare() {
  if (mode.value === 'text') compareText()
  else void compareExcel()
}

function clearAll() {
  text1.value = ''
  text2.value = ''
  f1.value = { path: '', options: [], col: null, loading: false }
  f2.value = { path: '', options: [], col: null, loading: false }
  rows.value = []
  header.value = '对比结果'
  baseline.value = 'file1'
}

async function copyResult() {
  if (rows.value.length === 0) {
    tip('复制失败', '没有可复制的结果', 'warn')
    return
  }
  const text = rows.value.map((r) => r.join('\t') + '\n').join('')
  const ok = await copyText(text)
  if (ok) {
    copied.value = true
    window.setTimeout(() => (copied.value = false), 1200)
  } else {
    tip('复制失败', '写入剪贴板失败', 'error')
  }
}

async function exportExcel() {
  if (rows.value.length === 0) {
    tip('导出失败', '没有可导出的结果', 'warn')
    return
  }
  let path = '对比结果.xlsx'
  if (isTauri()) {
    const p = await save({
      defaultPath: '对比结果.xlsx',
      filters: [{ name: 'Excel 表格', extensions: ['xlsx'] }],
    })
    if (typeof p !== 'string') return
    path = p
  }
  try {
    await exportRowsXlsx(
      path,
      '对比结果',
      header.value,
      rows.value.map((r) => r[0] ?? '')
    )
    tip('导出成功', `结果已导出到：\n${path}`, 'ok')
  } catch (e) {
    tip('导出失败', `导出过程中出错：${errText(e)}`, 'warn')
  }
}

function openMini() {
  void openCompareMini().catch((e) => tip('打不开小窗', errText(e), 'error'))
}

const showMiniBtn = () => isTauri() && !isShareMode() && !props.mini
</script>

<template>
  <ToolPanel title="列对比" desc="对比两列或多列内容，支持文本粘贴或 Excel 文件导入" :compact="mini">
    <!-- 上：数据源 + 输入（内容多时自己滚，不挤压下面的结果区） -->
    <div class="top">
      <div class="head-row">
        <template v-if="mini">
          <div class="ptitle">列对比</div>
          <div class="hint">对比两列或多列内容，支持文本粘贴或 Excel 文件导入</div>
        </template>
        <div class="grow" />
        <button
          v-if="showMiniBtn()"
          class="btn btn-sm"
          title="打开独立的置顶小窗（Esc 关闭）"
          @click="openMini"
        >
          <Icon name="external" :size="12" />小窗
        </button>
      </div>

      <div class="opts-row">
        <div class="group-box">
          <div class="gtitle">数据源</div>
          <div class="radios">
            <label><input v-model="mode" type="radio" value="text" />文本粘贴</label>
            <label><input v-model="mode" type="radio" value="excel" />Excel 文件</label>
          </div>
        </div>
        <div class="group-box">
          <div class="gtitle">对比模式</div>
          <div class="radios">
            <label><input v-model="kind" type="radio" value="same" />相同</label>
            <label><input v-model="kind" type="radio" value="different" />不同</label>
          </div>
        </div>
        <div v-if="mode === 'excel'" class="group-box">
          <div class="gtitle">对比基准</div>
          <div class="radios">
            <label><input v-model="baseline" type="radio" value="file1" />以文件1为基准</label>
            <label><input v-model="baseline" type="radio" value="file2" />以文件2为基准</label>
            <label><input v-model="baseline" type="radio" value="both" />显示所有差异</label>
          </div>
        </div>
      </div>

      <!-- 文本模式：两边各一个输入框 -->
      <div v-if="mode === 'text'" class="two-cols">
        <div class="col">
          <div class="glabel">第一组数据：</div>
          <textarea
            v-model="text1"
            class="area"
            placeholder="输入第一组数据，每行一条记录..."
            spellcheck="false"
          />
        </div>
        <div class="col">
          <div class="glabel">第二组数据：</div>
          <textarea
            v-model="text2"
            class="area"
            placeholder="输入第二组数据，每行一条记录..."
            spellcheck="false"
          />
        </div>
      </div>

      <!-- Excel 模式：两个文件行（可拖入 / 浏览）+ 列下拉 -->
      <div v-else class="excel-rows">
        <div v-for="num in [1, 2] as const" :key="num" class="excel-row">
          <div class="glabel shrink0">文件{{ num }}：</div>
          <div class="fpick">
            <PathPicker
              :model-value="(num === 1 ? f1 : f2).path"
              kind="file"
              :exts="['xlsx', 'xls', 'xlsm']"
              placeholder="选择 Excel 文件（支持拖拽）"
              @picked="pickFile(num, $event)"
            />
          </div>
          <div class="glabel shrink0">列：</div>
          <select
            class="input colsel"
            :value="(num === 1 ? f1 : f2).col == null ? '' : String((num === 1 ? f1 : f2).col)"
            @change="setCol(num, ($event.target as HTMLSelectElement).value)"
          >
            <option value="">—</option>
            <option
              v-for="o in (num === 1 ? f1 : f2).options"
              :key="o.index"
              :value="String(o.index)"
            >
              {{ o.label }}
            </option>
          </select>
        </div>
      </div>
    </div>

    <!-- 下：工具栏 + 结果标题 + 结果表（换行替换、分列同一套，三个模块底部对齐） -->
    <div class="bottom">
      <div class="bar">
        <button class="btn btn-primary btn-sm" :disabled="busy" @click="runCompare">
          <Icon name="play" :size="12" />执行对比
        </button>
        <button class="btn btn-sm" @click="clearAll">清空</button>
      </div>

      <div class="bar between">
        <div class="glabel">对比结果：</div>
        <div class="acts">
          <button class="btn btn-sm" :disabled="!rows.length" @click="copyResult">
            <Icon name="copy" :size="12" />{{ copied ? '已复制' : '复制结果' }}
          </button>
          <button class="btn btn-sm btn-accent" :disabled="!rows.length" @click="exportExcel">
            <Icon name="download" :size="12" />导出 Excel
          </button>
        </div>
      </div>

      <div class="result">
        <template v-if="rows.length">
          <div class="hrow">{{ header }}</div>
          <div v-for="(r, i) in rows" :key="i" class="drow">{{ r[0] ?? '' }}</div>
        </template>
        <div v-else class="empty">{{ busy ? '对比中…' : '对比结果将显示在这里...' }}</div>
      </div>
    </div>
  </ToolPanel>
</template>

<style scoped>
.top {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  overflow-y: auto;
}
.head-row {
  display: flex;
  align-items: baseline;
  gap: 12px;
  flex-wrap: wrap;
}
.ptitle {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
  white-space: nowrap;
}
.hint {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.55;
}
.grow {
  flex: 1;
}
.opts-row {
  display: flex;
  flex-wrap: wrap;
  align-items: stretch;
  gap: 10px;
}
.group-box {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--card) 55%, transparent);
}
.gtitle {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
}
.radios {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 14px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.radios label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  cursor: pointer;
  white-space: nowrap;
}
.two-cols {
  flex: 1;
  min-height: 120px;
  display: flex;
  gap: 12px;
}
.col {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.glabel {
  flex: none;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
  white-space: nowrap;
}
.shrink0 {
  flex: none;
}
.area {
  flex: 1;
  min-height: 80px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: 1.6;
  outline: none;
  resize: none;
  font-family: inherit;
}
.area:focus {
  border-color: var(--accent);
}
.excel-rows {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.excel-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.fpick {
  flex: 1;
  min-width: 0;
}
.colsel {
  flex: none;
  width: 160px;
  height: var(--ctl-h);
}
.bottom {
  flex: none;
  height: 42%;
  min-height: 190px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
}
.bar.between {
  justify-content: space-between;
}
.acts {
  display: flex;
  align-items: center;
  gap: 8px;
}
.result {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
}
.hrow {
  position: sticky;
  top: 0;
  padding: 6px 10px;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
}
.drow {
  padding: 5px 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  font-size: var(--fs-sm);
  color: var(--text);
  white-space: pre-wrap;
  word-break: break-all;
  line-height: 1.55;
  user-select: text;
}
.drow:hover {
  background: var(--card-hi);
}
.empty {
  height: 100%;
  min-height: 120px;
  display: grid;
  place-items: center;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
</style>
