<script setup lang="ts">
/**
 * 分列（照 V1.0 ColumnSplitter.tsx 移植）：按分隔符把每行文本拆成多列，结果可复制、可导出 Excel。
 * 与 V1.0 规则一致：分隔符里每个字符都算分隔符；行中间空列保留、行尾空列去掉；
 * 「连续分隔符合并」可选；「拆分后再替换」按规则改单元格。
 *
 * 预设 / 上次勾选状态存在后端 splitter.json；主页面和桌面小窗共用同一组预设，
 * 一边保存另一边会收到事件刷新列表。
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { save } from '@tauri-apps/plugin-dialog'
import { listen } from '@tauri-apps/api/event'
import ToolPanel from './ToolPanel.vue'
import Icon from '../Icon.vue'
import {
  exportTableXlsx,
  getSplitterState,
  openToolsMini,
  saveSplitterPresets,
  saveSplitterWork,
} from '../../api/modules'
import { errText, isShareMode, isTauri } from '../../api/client'
import { copyText } from '../../lib/clipboard'
import { askConfirm, askText, tip } from '../../lib/inline'
import {
  coerceWorkState,
  describeDelimiter,
  normalizeSplitterPresets,
  replaceCells,
  rulesOf,
  sameSplitterContent,
  splitLines,
  workStateToJson,
  type SplitterPreset,
  type SplitterPresets,
  type SplitterReplaceRule,
} from '../../lib/splitter'

const props = defineProps<{ mini?: boolean }>()

const delimiter = ref('')
const mergeConsecutive = ref(false)
const inputText = ref('')
/** splitLines 拆出来的原始结果；表格里显示的是按替换规则加工后的 */
const rawRows = ref<string[][]>([])
const replaceOn = ref(false)
const rules = ref<SplitterReplaceRule[]>([{ from: '.', to: '-' }])
const columns = ref<string[]>([])
const copyHeader = ref(false)
const presets = ref<SplitterPresets>({})
const preset = ref('')
const defaultPreset = ref('')
const presetsOk = ref(true)
const copied = ref(false)
const flash = ref<string | null>(null)
const moreOpen = ref(false)
/** 首次读取完成前不写配置，避免把默认值当成用户的选择存下去 */
let hydrated = false
let workTimer = 0
let flashTimer = 0

const presetNames = computed(() =>
  Object.keys(presets.value).sort((a, b) => a.localeCompare(b, 'zh'))
)
const delimiterLabel = computed(() => (delimiter.value ? describeDelimiter(delimiter.value) : ''))
const replaceRuleCount = computed(() => rules.value.filter((r) => r.from !== '').length)
/** 勾上「拆分后再替换」时，表格里看到的是加工后的值；复制/导出也用它 */
const rows = computed(() => (replaceOn.value ? replaceCells(rawRows.value, rules.value) : rawRows.value))

function showFlash(text: string) {
  flash.value = text
  window.clearTimeout(flashTimer)
  flashTimer = window.setTimeout(() => (flash.value = null), 1500)
}

async function notifyPresetsChanged() {
  if (!isTauri()) return
  try {
    const { emit } = await import('@tauri-apps/api/event')
    await emit('splitter-presets-changed')
  } catch {
    /* 小窗没开也无所谓 */
  }
}

async function writeWork() {
  if (!isTauri()) return
  try {
    await saveSplitterWork(
      workStateToJson({
        merge: mergeConsecutive.value,
        replaceOn: replaceOn.value,
        rules: rules.value.map((r) => ({ ...r })),
      })
    )
  } catch {
    /* 记住勾选失败不打断操作 */
  }
}

/** 预设没读出来时禁止写，避免拿空表覆盖掉磁盘上的全部预设 */
function presetWritable(): boolean {
  if (presetsOk.value) return true
  tip(
    '预设不可用',
    '预设没读出来，先不要保存，避免覆盖原文件。可检查 data\\settings\\splitter.json。',
    'error'
  )
  return false
}

async function applyState(
  loadedPresets: SplitterPresets,
  defaultName: string,
  work: ReturnType<typeof coerceWorkState>
) {
  presets.value = loadedPresets
  defaultPreset.value = defaultName
  let nextReplaceOn = false
  let nextRules = rulesOf()
  let nextMerge = false
  const value = defaultName ? loadedPresets[defaultName] : undefined
  if (defaultName && value) {
    preset.value = defaultName
    delimiter.value = value.delimiter
    nextMerge = value.merge
    nextReplaceOn = value.replaceOn === true
    nextRules = rulesOf(value.replace)
  }
  // 两个勾选状态都要记住：上次存的优先，不被默认预设里的旧值顶回去
  if (work) {
    nextMerge = work.merge
    nextReplaceOn = work.replaceOn
    if (work.rules.length > 0) nextRules = work.rules
  }
  mergeConsecutive.value = nextMerge
  replaceOn.value = nextReplaceOn
  rules.value = nextRules
}

onMounted(async () => {
  try {
    const st = await getSplitterState()
    const loaded = normalizeSplitterPresets(st.presets)
    let dn = (st.defaultName ?? '').trim()
    if (dn && loaded[dn] === undefined) {
      // 固定过的预设已被删掉：清掉配置里的标记，回落到内置规则（同 V1.0 loadSplitterState）
      dn = ''
      void saveSplitterPresets(loaded as unknown as Record<string, unknown>, '').catch(() => {})
    }
    await applyState(loaded, dn, coerceWorkState(st.work))
    presetsOk.value = st.ok !== false
    hydrated = true
    if (!st.ok) {
      tip(
        '预设不可用',
        '预设没读出来，这次先别保存，避免覆盖原文件。可检查 data\\settings\\splitter.json。',
        'error'
      )
    }
  } catch {
    // 读取失败也不让页面起不来；保存会被 presetsOk 挡住
    presetsOk.value = false
    hydrated = true
  }
})

/** 勾选状态 / 规则一改就存（400ms 防抖），重开程序还是上次的样子 */
watch(
  [mergeConsecutive, replaceOn, rules],
  () => {
    if (!hydrated) return
    window.clearTimeout(workTimer)
    workTimer = window.setTimeout(() => void writeWork(), 400)
  },
  { deep: true }
)

let unChanged: (() => void) | undefined
onMounted(async () => {
  if (!isTauri()) return
  unChanged = await listen('splitter-presets-changed', async () => {
    try {
      const st = await getSplitterState()
      if (st.ok === false) return
      const loaded = normalizeSplitterPresets(st.presets)
      presets.value = loaded
      defaultPreset.value = (st.defaultName ?? '').trim()
      if (preset.value && !loaded[preset.value]) preset.value = ''
    } catch {
      /* 读失败保持现状 */
    }
  })
})
onUnmounted(() => {
  window.clearTimeout(workTimer)
  window.clearTimeout(flashTimer)
  unChanged?.()
  if (hydrated) void writeWork()
})

/** 只写默认预设名，其它保持当前值 */
async function persistPresets(next: SplitterPresets, nextDefault: string) {
  await saveSplitterPresets(next as unknown as Record<string, unknown>, nextDefault)
  presets.value = next
  defaultPreset.value = nextDefault
}

function applyPreset(name: string) {
  preset.value = name
  columns.value = []
  rawRows.value = []
  if (!name) {
    delimiter.value = ''
    mergeConsecutive.value = false
    replaceOn.value = false
    rules.value = rulesOf()
    return
  }
  const value = presets.value[name]
  if (value === undefined) return
  delimiter.value = value.delimiter
  mergeConsecutive.value = value.merge
  replaceOn.value = value.replaceOn === true
  rules.value = rulesOf(value.replace)
}

async function onSavePreset(preferNew = false) {
  if (!presetWritable()) return
  if (!delimiter.value) {
    tip('提示', '先填好分隔符再存预设。', 'warn')
    return
  }
  const content: SplitterPreset = {
    delimiter: delimiter.value,
    merge: mergeConsecutive.value,
    replace: rules.value.filter((r) => r.from !== '').map((r) => ({ ...r })),
    replaceOn: replaceOn.value,
  }
  let defaultName = ''
  if (!preferNew) {
    for (const [name, value] of Object.entries(presets.value)) {
      if (sameSplitterContent(value, content)) {
        defaultName = name
        break
      }
    }
    if (!defaultName && preset.value && presets.value[preset.value]) defaultName = preset.value
  }
  const name = await askText(
    preferNew ? '新建预设' : '保存预设',
    preferNew ? '给这组分列设置起个名字：' : '保存到哪个预设（同名会覆盖）：',
    defaultName
  )
  if (!name) return
  const existing = presets.value[name]
  if (existing && !sameSplitterContent(existing, content)) {
    const ok = await askConfirm('覆盖预设', `预设「${name}」已存在，是否覆盖？`)
    if (!ok) return
  }
  const next = { ...presets.value, [name]: content }
  try {
    await persistPresets(next, defaultPreset.value)
    preset.value = name
    showFlash('已保存')
    void notifyPresetsChanged()
  } catch (e) {
    tip('保存失败', `没写进配置文件：${errText(e)}`, 'error')
  }
}

async function onToggleDefaultPreset() {
  if (!presetWritable()) return
  if (!preset.value) {
    tip('提示', '先在下拉框里选中一个预设，再设为默认', 'warn')
    return
  }
  const next = defaultPreset.value === preset.value ? '' : preset.value
  try {
    await persistPresets(presets.value, next)
  } catch (e) {
    tip('设置失败', `没写进配置文件：${errText(e)}`, 'error')
  }
}

async function onRenamePreset() {
  moreOpen.value = false
  if (!presetWritable()) return
  if (!preset.value) {
    tip('提示', '请先在下拉框里选中一个预设', 'warn')
    return
  }
  const next = await askText('重命名预设', '新名字：', preset.value)
  if (!next || next === preset.value) return
  if (next in presets.value) {
    tip('提示', '已经有同名预设了，换个名字。', 'warn')
    return
  }
  const updated: SplitterPresets = {}
  for (const [name, value] of Object.entries(presets.value)) {
    updated[name === preset.value ? next : name] = value
  }
  const nextDefault = defaultPreset.value === preset.value ? next : defaultPreset.value
  try {
    await persistPresets(updated, nextDefault)
    preset.value = next
    void notifyPresetsChanged()
  } catch (e) {
    tip('保存失败', `改名没写进文件：${errText(e)}`, 'error')
  }
}

async function onDeletePreset() {
  moreOpen.value = false
  if (!presetWritable()) return
  if (!preset.value) {
    tip('提示', '请先在下拉框里选中一个预设', 'warn')
    return
  }
  const ok = await askConfirm('删除预设', `确定删除预设「${preset.value}」？`)
  if (!ok) return
  const next = { ...presets.value }
  delete next[preset.value]
  const nextDefault = defaultPreset.value === preset.value ? '' : defaultPreset.value
  try {
    await persistPresets(next, nextDefault)
    // 只取消选中，当前分隔符/合并选项留着，用户还能继续用
    preset.value = ''
    void notifyPresetsChanged()
  } catch (e) {
    tip('保存失败', `删除没写进文件：${errText(e)}`, 'error')
  }
}

function runSplit() {
  if (!inputText.value.trim()) {
    tip('提示', '请输入需要分列的文本', 'warn')
    return
  }
  if (!delimiter.value) {
    tip('提示', '请输入分隔符', 'warn')
    return
  }
  try {
    const data = splitLines(inputText.value, delimiter.value, mergeConsecutive.value)
    if (data.length === 0) {
      tip('提示', '没有有效的数据', 'warn')
      return
    }
    let maxCols = 1
    for (const r of data) {
      if (r.length > maxCols) maxCols = r.length
    }
    columns.value = Array.from({ length: maxCols }, (_, i) => `列${i + 1}`)
    rawRows.value = data
  } catch (e) {
    tip('分列失败', `处理文本时出错：${errText(e)}`, 'error')
  }
}

function updateRule(i: number, patch: Partial<SplitterReplaceRule>) {
  rules.value = rules.value.map((r, idx) => (idx === i ? { ...r, ...patch } : r))
}
function addRule() {
  rules.value = [...rules.value, { from: '', to: '' }]
}
function removeRule(i: number) {
  const next = rules.value.filter((_, idx) => idx !== i)
  rules.value = next.length > 0 ? next : [{ from: '', to: '' }]
}

function clearAll() {
  inputText.value = ''
  columns.value = []
  rawRows.value = []
}

/** 分隔符输入框里按 Tab 不切焦点，直接输入制表符（Excel 复制过来就是 Tab 分隔） */
function handleDelimiterKeyDown(e: KeyboardEvent) {
  if (e.key !== 'Tab' || e.shiftKey) return
  e.preventDefault()
  const el = e.currentTarget as HTMLInputElement
  const start = el.selectionStart ?? delimiter.value.length
  const end = el.selectionEnd ?? start
  preset.value = ''
  delimiter.value = delimiter.value.slice(0, start) + '\t' + delimiter.value.slice(end)
  requestAnimationFrame(() => {
    el.setSelectionRange(start + 1, start + 1)
  })
}

function paddedRows(): string[][] {
  return rows.value.map((r) => Array.from({ length: columns.value.length }, (_, i) => r[i] ?? ''))
}

async function copyResult() {
  if (rows.value.length === 0) {
    tip('复制失败', '没有可复制的结果', 'warn')
    return
  }
  const body = paddedRows().map((r) => r.join('\t'))
  const lines = copyHeader.value ? [columns.value.join('\t'), ...body] : body
  if (await copyText(lines.join('\n') + '\n')) {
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
  let path = '分列结果.xlsx'
  if (isTauri()) {
    const p = await save({
      defaultPath: '分列结果.xlsx',
      filters: [{ name: 'Excel 表格', extensions: ['xlsx'] }],
    })
    if (typeof p !== 'string') return
    path = p
  }
  try {
    await exportTableXlsx(path, '分列结果', columns.value, paddedRows())
    tip('导出成功', `结果已导出到：\n${path}`, 'ok')
  } catch (e) {
    tip('导出失败', `导出过程中出错：${errText(e)}`, 'warn')
  }
}

function openMini() {
  void openToolsMini('splitter').catch((e) => tip('打不开小窗', errText(e), 'error'))
}

const showMiniBtn = () => isTauri() && !isShareMode() && !props.mini
</script>

<template>
  <ToolPanel
    title="分列"
    desc="根据指定分隔符将文本分列，空值会保留在原位"
    :compact="mini"
  >
    <!-- 上：预设 + 分隔符 + 输入（内容多时自己滚，不挤压下面的输出区） -->
    <div class="top" :class="{ mini }">
      <div class="head-row">
        <template v-if="mini">
          <div class="ptitle">分列</div>
          <div class="hint" title="根据指定分隔符将文本分列，空值会保留在原位">
            根据指定分隔符将文本分列，空值会保留在原位
          </div>
        </template>
        <div class="grow" />
        <button
          v-if="showMiniBtn()"
          class="btn btn-sm"
          title="打开桌面小窗（小窗里可切换分列/换行替换，Esc 关闭）"
          @click="openMini"
        >
          <Icon name="external" :size="12" />桌面小窗
        </button>
      </div>

      <!-- 预设行 -->
      <div class="row wrap">
        <span class="glabel shrink0">预设：</span>
        <select
          class="input psel"
          :value="preset"
          title="选中预设即套用分隔符和合并选项"
          @change="applyPreset(($event.target as HTMLSelectElement).value)"
        >
          <option value="">内置默认</option>
          <option v-for="n in presetNames" :key="n" :value="n">
            {{ defaultPreset === n ? `${n}（默认）` : n }}
          </option>
        </select>
        <button
          class="btn btn-sm"
          :disabled="!preset"
          :title="
            !preset
              ? '先选中一个预设'
              : defaultPreset === preset
                ? '取消固定，打开本页时不再自动套用这个预设'
                : '固定为默认：下次打开分列时自动套用这个预设'
          "
          @click="onToggleDefaultPreset"
        >
          {{ preset && defaultPreset === preset ? '取消默认' : '设为默认' }}
        </button>
        <button
          class="btn btn-sm"
          :title="
            preset
              ? '把当前分隔符和合并选项保存到选中的预设（同名覆盖）'
              : '给当前设置起个名字，存成新预设'
          "
          @click="onSavePreset(!preset)"
        >
          {{ flash ?? (preset ? '保存预设' : '新建预设') }}
        </button>
        <div class="menu-wrap">
          <button class="btn btn-sm" title="重命名 / 删除预设" @click="moreOpen = !moreOpen">
            更多 ▾
          </button>
          <template v-if="moreOpen">
            <div class="menu-mask" @click="moreOpen = false" />
            <div class="menu">
              <button type="button" class="mitem" :disabled="!preset" @click="onRenamePreset">
                ✎ 重命名预设…
              </button>
              <button type="button" class="mitem" :disabled="!preset" @click="onDeletePreset">
                删除预设…
              </button>
            </div>
          </template>
        </div>
      </div>

      <!-- 分隔符 -->
      <div class="row wrap">
        <span class="glabel shrink0">分隔符：</span>
        <input
          class="input dinput"
          placeholder="输入分隔符，支持多个，如：+- 或 +,-"
          spellcheck="false"
          :value="delimiter"
          @input="preset = ''; delimiter = ($event.target as HTMLInputElement).value"
          @keydown="handleDelimiterKeyDown"
        />
        <span v-if="delimiterLabel" class="hint">识别为：{{ delimiterLabel }}</span>
        <span
          v-else-if="mini"
          class="hint"
          title="按 Tab 键可直接输入制表符（从 Excel 复制的内容就是 Tab 分隔）"
        >
          Tab 可直接输入制表符
        </span>
        <span v-else class="hint">按 Tab 键可直接输入制表符（从 Excel 复制的内容就是 Tab 分隔）</span>
      </div>

      <!-- 合并连续 -->
      <div class="row wrap">
        <label class="chk">
          <input v-model="mergeConsecutive" type="checkbox" @change="preset = ''" />
          连续分隔符合并为一个
        </label>
        <span
          v-if="mini"
          class="hint"
          title="默认不合并：中间的空列会保留，避免某个字段为空时整行左移；用空格对齐的文本可以勾上。"
        >
          默认不合并，空列保留
        </span>
        <span v-else class="hint">
          默认不合并：中间的空列会保留，避免某个字段为空时整行左移；用空格对齐的文本可以勾上。
        </span>
      </div>

      <!-- 拆分后再替换 -->
      <div class="row wrap">
        <label class="chk">
          <input v-model="replaceOn" type="checkbox" />
          拆分后再替换
        </label>
        <template v-if="replaceOn">
          <div class="rules">
            <span v-for="(rule, i) in rules" :key="i" class="rule-chip">
              <input
                class="input rinput"
                :value="rule.from"
                placeholder="."
                title="要换掉的字符，可以填多个，比如 . 或 /"
                spellcheck="false"
                @input="updateRule(i, { from: ($event.target as HTMLInputElement).value })"
              />
              <span class="hint shrink0">换成</span>
              <input
                class="input rinput"
                :value="rule.to"
                placeholder="-"
                title="替换成什么；留空就是直接去掉"
                spellcheck="false"
                @input="updateRule(i, { to: ($event.target as HTMLInputElement).value })"
              />
              <button class="xbtn" title="删掉这条替换" aria-label="删掉这条替换" @click="removeRule(i)">
                ×
              </button>
            </span>
            <button class="btn btn-sm" @click="addRule">＋ 再加一条</button>
            <span class="hint" :class="{ warn: replaceRuleCount === 0 }">
              {{
                replaceRuleCount === 0
                  ? '「原字符」填上才生效，比如 . 换成 -'
                  : '按顺序生效，只动单元格里的文字，不动分隔符'
              }}
            </span>
          </div>
        </template>
        <span
          v-if="mini"
          class="hint"
          title="勾上就能把结果里的字符换掉，比如 2017.11.17 → 2017-11-17（不用切到换行替换）"
        >
          可把结果里的字符换掉，如 2017.11.17 → 2017-11-17
        </span>
        <span v-else class="hint">
          勾上就能把结果里的字符换掉，比如 2017.11.17 → 2017-11-17（不用切到换行替换）
        </span>
      </div>

      <div class="glabel">输入文本：</div>
      <textarea
        v-model="inputText"
        class="area"
        placeholder="在此输入需要分列的文本，每行一条记录..."
        spellcheck="false"
      />
    </div>

    <!-- 下：工具栏 + 输出标题 + 结果表 -->
    <div class="bottom" :class="{ mini }">
      <div class="bar">
        <button class="btn btn-primary btn-sm" @click="runSplit">
          <Icon name="play" :size="12" />执行分列
        </button>
        <button class="btn btn-sm" @click="clearAll">清空</button>
        <span v-if="rows.length > 0" class="hint">{{ rows.length }} 行 × {{ columns.length }} 列</span>
      </div>

      <div class="bar between">
        <div class="glabel">分列结果：</div>
        <div class="acts">
          <label class="chk">
            <input v-model="copyHeader" type="checkbox" />
            复制时带表头
          </label>
          <button class="btn btn-sm" :disabled="!rows.length" @click="copyResult">
            <Icon name="copy" :size="12" />{{ copied ? '已复制' : '复制结果' }}
          </button>
          <button class="btn btn-sm btn-accent" :disabled="!rows.length" @click="exportExcel">
            <Icon name="download" :size="12" />导出 Excel
          </button>
        </div>
      </div>

      <div class="result">
        <template v-if="columns.length > 0">
          <div class="hrow">
            <span v-for="(c, i) in columns" :key="i" class="hcell">{{ c }}</span>
          </div>
          <div v-for="(r, ri) in rows" :key="ri" class="drow">
            <span v-for="(c, ci) in columns" :key="ci" class="dcell" :title="r[ci] ?? ''">
              {{ r[ci] ?? '' }}
            </span>
          </div>
        </template>
        <div v-else class="empty">分列结果将显示在这里...</div>
      </div>
    </div>
  </ToolPanel>
</template>

<style scoped>
/*
 * 上下两块不单独成盒：把设置项、工具栏和两个区域放进同一个列向 flex，
 * 输入框与结果区同为 flex: 1 1 0 → 高度永远相等（其他内容占完后对半分）。
 */
.top,
.bottom {
  display: contents;
}
:deep(.tbody) {
  gap: 8px;
}
.top > :not(.area),
.bottom > :not(.area):not(.result) {
  flex: none;
}
.head-row {
  display: flex;
  align-items: center;
  gap: 10px;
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
.hint.warn {
  color: var(--warn, #d9962f);
}
.grow {
  flex: 1;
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
.row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.row.wrap {
  flex-wrap: wrap;
}
.input {
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs-sm);
  outline: none;
  min-width: 0;
}
.input:focus {
  border-color: var(--accent);
}
.psel {
  width: 200px;
}
.dinput {
  width: 240px;
  max-width: 100%;
}
.chk {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  cursor: pointer;
  white-space: nowrap;
}
.menu-wrap {
  position: relative;
}
.menu-mask {
  position: fixed;
  inset: 0;
  z-index: 500;
}
.menu {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  z-index: 501;
  min-width: 168px;
  padding: 4px;
  border: 1px solid var(--border-hi);
  border-radius: var(--radius-box);
  background: var(--panel);
  box-shadow: 0 12px 30px rgba(0, 0, 0, 0.28);
  display: flex;
  flex-direction: column;
}
.mitem {
  display: block;
  width: 100%;
  padding: 7px 10px;
  border: 0;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text);
  font-size: var(--fs-sm);
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
}
.mitem:hover:not(:disabled) {
  background: var(--card-hi);
}
.mitem:disabled {
  color: var(--text-dim);
  opacity: 0.6;
  cursor: default;
}
.rules {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
.rule-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 3px 6px 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: color-mix(in srgb, var(--card) 50%, transparent);
}
.rinput {
  width: 72px;
  height: 26px;
  padding: 0 6px;
  text-align: center;
}
.xbtn {
  border: 0;
  background: none;
  color: var(--text-dim);
  font-size: 13px;
  cursor: pointer;
  padding: 0 4px;
}
.xbtn:hover {
  color: var(--danger);
}
.area {
  flex: 1 1 0;
  min-height: 88px;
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
.bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.bar.between {
  justify-content: space-between;
}
.acts {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.result {
  /* 基准 18px = 输入框上下 padding(16) + 上下边框(2)：抵消 textarea 的基准差，才能和输入框等高 */
  flex: 1 1 18px;
  min-height: 88px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
}
.hrow,
.drow {
  display: flex;
  min-width: max-content;
}
.hrow {
  position: sticky;
  top: 0;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
}
.drow {
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  font-size: var(--fs-sm);
}
.drow:hover {
  background: var(--card-hi);
}
.hcell,
.dcell {
  flex: 1 0 110px;
  min-width: 90px;
  padding: 5px 10px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  border-right: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
}
.dcell {
  color: var(--text);
  user-select: text;
}
.empty {
  height: 100%;
  min-height: 120px;
  display: grid;
  place-items: center;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}

/* 小窗（默认 420×560）：提示收成一行、预设/分隔符行不换行；输入框与结果区仍各占一半（同桌面版） */
.top.mini .head-row,
.top.mini .row.wrap {
  gap: 6px;
}
.top.mini .row > .hint,
.top.mini .head-row > .hint {
  flex: 1 1 0;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.top.mini .row.wrap > .btn,
.top.mini .menu-wrap {
  flex: none;
}
.top.mini .psel {
  flex: 1 1 110px;
  width: auto;
  min-width: 80px;
  max-width: 200px;
}
.top.mini .dinput {
  flex: 1 1 100px;
  width: auto;
  min-width: 90px;
}
</style>
