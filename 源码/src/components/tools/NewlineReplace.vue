<script setup lang="ts">
/**
 * 换行替换（照 V1.0 NewlineReplacer.tsx 移植）：
 * 多条「查找 → 替换」规则从上到下依次执行；查找留空或 ^p 表示换行符，替换留空表示删除。
 * 支持整组规则预设（旧版单内容预设回填到「替换为」）、固定默认预设、去重、转义、正则。
 *
 * 主页面与桌面小窗共用本组件与同一份预设/默认预设；一边改了另一边收到事件刷新。
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { open as openDialog, save } from '@tauri-apps/plugin-dialog'
import { listen } from '@tauri-apps/api/event'
import ToolPanel from './ToolPanel.vue'
import Icon from '../Icon.vue'
import {
  exportNewlinePresets,
  getNewlineDefault,
  getNewlinePresets,
  importNewlinePresets,
  openToolsMini,
  saveNewlineDefault,
  saveNewlinePresets,
  type NewlinePreset,
} from '../../api/modules'
import { errText, isShareMode, isTauri } from '../../api/client'
import { copyText } from '../../lib/clipboard'
import { askConfirm, askText, tip } from '../../lib/inline'
import {
  doReplaceRules,
  newRule,
  normalizePresets,
  ruleMode,
  ruleSummary,
  sameRules,
  type Presets,
  type PresetValue,
  type ReplaceRule,
  type StoredRule,
} from '../../lib/textTools'

const props = defineProps<{ mini?: boolean }>()

const rules = ref<ReplaceRule[]>([newRule('', ' ')])
const activeRule = ref(0)
const editingRules = ref(true)
const inputText = ref('')
const outputText = ref('')
const deduplicate = ref(true)
const useEscape = ref(true)
const presets = ref<Presets>({})
const preset = ref('')
const presetsOk = ref(true)
const defaultPreset = ref('')
const moreOpen = ref(false)
const copied = ref(false)
const flash = ref<string | null>(null)
let flashTimer = 0
let alive = true

const presetNames = computed(() =>
  Object.keys(presets.value).sort((a, b) => a.localeCompare(b, 'zh'))
)
const ruleLine = computed(() => ruleSummary(rules.value))
const HINT =
  '点「设为默认」固定预设，下次打开自动套用；「更多」里可重命名 / 删除 / 导入 / 导出；选「内置默认」恢复成一条「换行 → 空格」。规则左边的「Aa / .*」按钮切换普通替换与正则，正则时替换里可用 $1 $2 引用括号内容。'

async function notifyChanged() {
  if (!isTauri()) return
  try {
    const { emit } = await import('@tauri-apps/api/event')
    await emit('newline-presets-changed')
  } catch {
    /* 小窗没开也无所谓 */
  }
}

function showFlash(text: string) {
  flash.value = text
  window.clearTimeout(flashTimer)
  flashTimer = window.setTimeout(() => (flash.value = null), 1500)
}

function resetToDefault() {
  rules.value = [newRule('', ' ')]
  activeRule.value = 0
  editingRules.value = true
  preset.value = ''
  outputText.value = ''
}

function applyPreset(name: string) {
  if (!name) {
    resetToDefault()
    return
  }
  preset.value = name
  outputText.value = ''
  const value = presets.value[name]
  if (value === undefined) return
  if (typeof value === 'string') {
    // 旧版预设只记了「替换为」的内容，回填到当前停留在的那条规则
    const index = rules.value[activeRule.value] ? activeRule.value : 0
    rules.value = rules.value.map((r, i) => (i === index ? { ...r, replace: value } : r))
    editingRules.value = true
    return
  }
  rules.value = value.map((r) => newRule(r.find, r.replace, ruleMode(r)))
  activeRule.value = 0
  editingRules.value = false
}

async function loadPresetsOnly() {
  try {
    const loaded = normalizePresets(await getNewlinePresets())
    presets.value = loaded
    presetsOk.value = true
    return loaded
  } catch {
    return null
  }
}

onMounted(async () => {
  let loaded: Presets = {}
  let readOk = false
  try {
    loaded = normalizePresets(await getNewlinePresets())
    readOk = true
  } catch {
    /* 读失败：下面置 presetsOk=false，禁止写 */
  }
  if (!alive) return
  presets.value = loaded
  presetsOk.value = readOk
  if (!readOk) {
    defaultPreset.value = ''
    return
  }
  let pinned = ''
  try {
    pinned = ((await getNewlineDefault()) ?? '').trim()
  } catch {
    /* 读不到就按「没有固定默认预设」处理 */
  }
  if (!alive) return
  if (pinned && loaded[pinned] === undefined) {
    // 固定过的预设已被删掉：清掉配置里的标记，回落到内置规则
    pinned = ''
    void saveNewlineDefault('').catch(() => {})
  }
  defaultPreset.value = pinned
  if (!pinned) return
  // 打开本页时自动套用固定默认预设
  const value = loaded[pinned]!
  preset.value = pinned
  if (Array.isArray(value)) {
    rules.value = value.map((r) => newRule(r.find, r.replace, ruleMode(r)))
    activeRule.value = 0
    editingRules.value = false
  } else {
    rules.value = rules.value.map((r, i) => (i === 0 ? { ...r, replace: value } : r))
  }
})

let unChanged: (() => void) | undefined
onMounted(async () => {
  if (!isTauri()) return
  unChanged = await listen('newline-presets-changed', async () => {
    const loaded = await loadPresetsOnly()
    if (!loaded) return
    const cur = preset.value
    if (cur && loaded[cur] === undefined) {
      // 正在用的预设被删/改名了，回到内置规则
      preset.value = ''
      rules.value = [newRule('', ' ')]
      outputText.value = ''
    }
  })
})
onUnmounted(() => {
  alive = false
  window.clearTimeout(flashTimer)
  unChanged?.()
})

async function savePresets(next: Presets): Promise<boolean> {
  try {
    await saveNewlinePresets(next as unknown as Record<string, NewlinePreset>)
    presets.value = next
    presetsOk.value = true
    void notifyChanged()
    return true
  } catch (e) {
    tip('保存失败', `预设没写进去：${errText(e)}`, 'error')
    return false
  }
}

/** 预设没读出来时禁止写，避免拿空表覆盖掉磁盘上的全部预设 */
function presetWritable(): boolean {
  if (presetsOk.value) return true
  tip(
    '预设不可用',
    '预设文件读取失败，先不要保存，避免覆盖原文件。可检查 data\\settings\\newline_replace.json。',
    'error'
  )
  return false
}

async function writeDefaultPreset(name: string): Promise<boolean> {
  try {
    await saveNewlineDefault(name)
    defaultPreset.value = name
    return true
  } catch (e) {
    tip('保存默认预设失败', errText(e), 'error')
    return false
  }
}

function updateRule(id: string, patch: Partial<StoredRule>) {
  preset.value = ''
  rules.value = rules.value.map((r) => (r.id === id ? { ...r, ...patch } : r))
}

function addRule() {
  preset.value = ''
  activeRule.value = rules.value.length
  rules.value = [...rules.value, newRule('', '')]
}

function removeRule(id: string) {
  if (rules.value.length <= 1) return
  preset.value = ''
  activeRule.value = 0
  rules.value = rules.value.filter((r) => r.id !== id)
}

function swapRule(id: string) {
  preset.value = ''
  rules.value = rules.value.map((r) =>
    r.id === id ? { ...r, find: r.replace, replace: r.find } : r
  )
}

function storedRules(): StoredRule[] {
  return rules.value
    .filter((r) => r.find !== '' || r.replace !== '')
    .map(({ find, replace, mode }) =>
      mode === 'regex' ? { find, replace, mode } : { find, replace }
    )
}

function samePreset(value: PresetValue, content: StoredRule[]): boolean {
  return Array.isArray(value) && sameRules(content, value)
}

async function onSavePreset(preferNew = false) {
  if (!presetWritable()) return
  const content = storedRules()
  if (content.length === 0) {
    tip('提示', '当前规则是空的，先填好再存预设。', 'warn')
    return
  }
  let defaultName = ''
  if (!preferNew) {
    for (const [name, value] of Object.entries(presets.value)) {
      if (samePreset(value, content)) {
        defaultName = name
        break
      }
    }
    if (!defaultName && preset.value) defaultName = preset.value
  }
  const name = await askText(
    preferNew ? '新建预设' : '保存预设',
    preferNew ? '给当前规则起个名字：' : '保存到哪个预设（同名会覆盖）：',
    defaultName
  )
  if (!name) return
  if (name in presets.value && !samePreset(presets.value[name]!, content)) {
    const ok = await askConfirm('覆盖预设', `预设「${name}」已存在，是否覆盖？`)
    if (!ok) return
  }
  const next = { ...presets.value, [name]: content }
  if (await savePresets(next)) {
    preset.value = name
    editingRules.value = false
    showFlash('已保存')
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
  if (await savePresets(next)) {
    if (defaultPreset.value === preset.value) await writeDefaultPreset('')
    preset.value = ''
    editingRules.value = true
  }
}

async function onRenamePreset() {
  moreOpen.value = false
  if (!presetWritable()) return
  if (!preset.value) {
    tip('提示', '请先在下拉框里选中一个预设', 'warn')
    return
  }
  const oldName = preset.value
  const next = await askText('重命名预设', '新名字：', oldName)
  if (!next || next === oldName) return
  if (next in presets.value) {
    tip('提示', '已经有同名预设了，换个名字。', 'warn')
    return
  }
  const updated: Presets = {}
  for (const [name, value] of Object.entries(presets.value)) {
    updated[name === oldName ? next : name] = value
  }
  if (await savePresets(updated)) {
    if (defaultPreset.value === oldName) await writeDefaultPreset(next)
    preset.value = next
  } else {
    tip('保存失败', '改名没写进文件，请检查 data\\settings\\newline_replace.json。', 'error')
  }
}

async function onToggleDefaultPreset() {
  if (!preset.value) {
    tip('提示', '先在下拉框里选中一个预设，再设为默认', 'warn')
    return
  }
  const clearing = defaultPreset.value === preset.value
  if (await writeDefaultPreset(clearing ? '' : preset.value)) {
    tip(
      clearing ? '已取消默认' : '已设为默认',
      clearing
        ? `打开「换行替换」时不再自动套用预设「${preset.value}」。`
        : `下次打开「换行替换」会自动套用预设「${preset.value}」，下拉框里仍可随时换成其他预设。`,
      'ok'
    )
  }
}

async function onExportPresets() {
  const count = Object.keys(presets.value).length
  if (count === 0) {
    tip('提示', '还没有预设，先存几个再导出', 'warn')
    return
  }
  let path = '换行替换预设.json'
  if (isTauri()) {
    const p = await save({
      defaultPath: '换行替换预设.json',
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (typeof p !== 'string') return
    path = p
  }
  const target = /\.json$/i.test(path) ? path : `${path}.json`
  try {
    await exportNewlinePresets(target, presets.value as unknown as Record<string, NewlinePreset>)
    tip('导出完成', `已导出 ${count} 个预设到「${target.split(/[\\/]/).pop()}」。`, 'ok')
  } catch (e) {
    tip('导出失败', `文件没写进去：${errText(e)}`, 'error')
  }
}

async function onImportPresets() {
  moreOpen.value = false
  if (!presetWritable()) return
  if (!isTauri()) return
  const p = await openDialog({ multiple: false, filters: [{ name: 'JSON', extensions: ['json'] }] })
  if (typeof p !== 'string') return
  let incoming: Presets
  try {
    incoming = normalizePresets(await importNewlinePresets(p))
  } catch (e) {
    tip('导入失败', errText(e), 'error')
    return
  }
  const names = Object.keys(incoming)
  if (names.length === 0) {
    tip('导入失败', '文件里没有可用的预设', 'error')
    return
  }
  const conflicts = names.filter((n) => n in presets.value).length
  const ok = await askConfirm(
    '确认导入',
    `文件里读到 ${names.length} 个预设${
      conflicts > 0 ? `，其中 ${conflicts} 个与现有同名（用文件里的覆盖）` : ''
    }。导入后与当前 ${Object.keys(presets.value).length} 个预设合并。`
  )
  if (!ok) return
  const next: Presets = { ...presets.value }
  for (const [name, value] of Object.entries(incoming)) next[name] = value
  if (await savePresets(next)) {
    preset.value = ''
    tip('导入完成', `已导入 ${names.length} 个预设并保存。`, 'ok')
  }
}

function runReplace() {
  if (!inputText.value.trim()) {
    tip('提示', '请输入需要处理的文本', 'warn')
    return
  }
  const usable = storedRules()
  if (usable.length === 0) {
    tip('提示', '请先填写替换规则', 'warn')
    return
  }
  const errors: string[] = []
  const result = doReplaceRules(
    inputText.value,
    usable,
    deduplicate.value,
    useEscape.value,
    (m) => errors.push(m)
  )
  outputText.value = result
  if (errors.length > 0) {
    tip('正则写错了', `${errors.join('\n')}\n这一条已跳过，其余规则照常执行。`, 'error')
  }
}

function clearAll() {
  inputText.value = ''
  outputText.value = ''
}

async function copyOutput() {
  if (!outputText.value) {
    tip('复制失败', '没有可复制的结果', 'warn')
    return
  }
  if (await copyText(outputText.value)) {
    copied.value = true
    window.setTimeout(() => (copied.value = false), 1200)
  } else {
    tip('复制失败', '写入剪贴板失败', 'error')
  }
}

function toggleMode(rule: ReplaceRule) {
  updateRule(rule.id, { mode: rule.mode === 'regex' ? 'text' : 'regex' } as Partial<StoredRule>)
}

function openMini() {
  void openToolsMini('newline').catch((e) => tip('打不开小窗', errText(e), 'error'))
}

const showMiniBtn = () => isTauri() && !isShareMode() && !props.mini
</script>

<template>
  <ToolPanel title="换行替换" desc="把换行符批量替换掉，支持多规则 / 正则 / 预设" :compact="mini">
    <!-- 上：规则 + 输入（内容多时自己滚，不挤压下面的输出区） -->
    <div class="top" :class="{ mini }">
      <div class="head-row">
        <div class="glabel">替换规则</div>
        <div class="grow" />
        <div class="head-acts">
          <button
            v-if="showMiniBtn()"
            class="btn btn-sm"
            title="打开桌面小窗（小窗里可切换换行替换/分列，Esc 关闭）"
            @click="openMini"
          >
            <Icon name="external" :size="12" />桌面小窗
          </button>
          <template v-if="editingRules">
            <button class="btn btn-sm" title="添加一条规则，按从上到下的顺序执行" @click="addRule">
              ＋ 添加规则
            </button>
            <button class="btn btn-sm" title="收起规则列表，只显示一行摘要" @click="editingRules = false">
              完成编辑
            </button>
          </template>
          <button
            v-else
            class="btn btn-sm"
            title="展开规则列表，可逐条修改"
            @click="editingRules = true"
          >
            {{ preset ? '编辑预设' : '编辑规则' }}
          </button>
        </div>
      </div>

      <!-- 规则编辑区 -->
      <div v-if="editingRules" class="rule-list">
        <div v-for="(rule, index) in rules" :key="rule.id" class="rule-row">
          <span class="idx">{{ index + 1 }}</span>
          <input
            class="input rfind"
            :placeholder="
              rule.mode === 'regex'
                ? '正则表达式（例：(\\d{4})年(\\d{1,2})月）'
                : '查找内容（留空 = 换行符，也可填 ^p）'
            "
            spellcheck="false"
            :value="rule.find"
            @focus="activeRule = index"
            @input="updateRule(rule.id, { find: ($event.target as HTMLInputElement).value })"
          />
          <button
            type="button"
            class="mode-btn"
            :class="{ regex: rule.mode === 'regex' }"
            :title="
              rule.mode === 'regex'
                ? '当前：正则匹配（点一下改回普通文本替换）'
                : '当前：普通文本替换（点一下改成正则，替换里可用 $1 $2 引用括号）'
            "
            @click="toggleMode(rule)"
          >
            {{ rule.mode === 'regex' ? '.*' : 'Aa' }}
          </button>
          <button
            type="button"
            class="btn btn-sm swap"
            title="对调这一行的「查找内容」和「替换为」"
            @click="swapRule(rule.id)"
          >
            ⇅
          </button>
          <input
            class="input rreplace"
            :placeholder="
              rule.mode === 'regex'
                ? '替换为（可用 $1 $2 引用括号，留空 = 删除）'
                : '替换为（留空 = 删除，^p = 换行）'
            "
            spellcheck="false"
            :value="rule.replace"
            @focus="activeRule = index"
            @input="updateRule(rule.id, { replace: ($event.target as HTMLInputElement).value })"
          />
          <button
            type="button"
            class="btn btn-sm"
            :disabled="rules.length <= 1"
            :title="rules.length <= 1 ? '至少保留一条规则' : '删除这一条规则'"
            @click="removeRule(rule.id)"
          >
            ×
          </button>
        </div>
      </div>

      <!-- 折叠后的摘要 -->
      <div v-else class="summary-card">
        <span class="sum-title">
          {{ preset ? `预设：${preset}${preset === defaultPreset ? '（默认）' : ''}` : '当前规则' }}
        </span>
        <span class="hint ellipsis" :title="ruleLine">{{ ruleLine }}</span>
      </div>

      <!-- 预设行 -->
      <div class="row wrap">
        <span class="glabel shrink0">预设：</span>
        <select
          class="input psel"
          :value="preset"
          title="选中即回填整组规则；带「默认」的预设会在打开本页时自动套用（旧版单内容预设只回填当前行的「替换为」）"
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
                : '固定为默认：下次打开「换行替换」时自动套用这个预设，下拉框仍可换其他预设'
          "
          @click="onToggleDefaultPreset"
        >
          {{ preset && defaultPreset === preset ? '取消默认' : '设为默认' }}
        </button>
        <button
          class="btn btn-sm"
          :title="
            preset
              ? '把当前规则保存到选中的预设（同名覆盖）'
              : '给当前规则起个名字，存成新预设'
          "
          @click="onSavePreset(!preset)"
        >
          {{ flash ?? (preset ? '保存预设' : '新建预设') }}
        </button>
        <div class="menu-wrap">
          <button class="btn btn-sm" title="重命名 / 删除 / 导入 / 导出预设" @click="moreOpen = !moreOpen">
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
              <div class="msep" />
              <button type="button" class="mitem" @click="onImportPresets">导入预设…</button>
              <button type="button" class="mitem" @click="moreOpen = false; onExportPresets()">
                导出预设…
              </button>
            </div>
          </template>
        </div>
      </div>

      <div class="hint" :title="mini ? HINT : undefined">{{ HINT }}</div>

      <div class="glabel">输入文本：</div>
      <textarea
        v-model="inputText"
        class="area"
        placeholder="在此输入需要处理的文本..."
        spellcheck="false"
      />
    </div>

    <!-- 下：工具栏 + 输出 -->
    <div class="bottom" :class="{ mini }">
      <div class="bar">
        <button class="btn btn-primary btn-sm" @click="runReplace">
          <Icon name="play" :size="12" />执行替换
        </button>
        <button class="btn btn-sm" @click="clearAll">清空</button>
        <span class="gap8" />
        <label class="chk" title="去除连续重复的行">
          <input v-model="deduplicate" type="checkbox" />去重
        </label>
        <label class="chk" title="开启后，输入里的 \n \t \r \\ 会还原成真实字符">
          <input v-model="useEscape" type="checkbox" />转义
        </label>
      </div>

      <div class="bar between">
        <div class="glabel">输出结果：</div>
        <button class="btn btn-sm" :disabled="!outputText" @click="copyOutput">
          <Icon name="copy" :size="12" />{{ copied ? '已复制' : '复制结果' }}
        </button>
      </div>

      <textarea
        class="area out"
        readonly
        placeholder="替换结果将显示在这里..."
        :value="outputText"
      />
    </div>
  </ToolPanel>
</template>

<style scoped>
/*
 * 上下两块不单独成盒：把规则/工具栏和两个文本框放进同一个列向 flex，
 * 输入框与输出框同为 flex: 1 1 0 → 高度永远相等（标题栏、规则、按钮占完剩下的对半分）。
 */
.top,
.bottom {
  display: contents;
}
:deep(.tbody) {
  gap: 8px;
}
.top > :not(.area),
.bottom > :not(.area) {
  flex: none;
}
.head-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.head-acts {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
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
.hint {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.55;
}
.ellipsis {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.rule-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.rule-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}
.idx {
  flex: none;
  width: 16px;
  text-align: right;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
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
.rfind,
.rreplace {
  flex: 1 1 120px;
  max-width: 300px;
}
.mode-btn {
  flex: none;
  height: var(--ctl-h);
  width: var(--ctl-h);
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.mode-btn.regex {
  border-color: var(--info, #4c8df6);
  color: var(--info, #4c8df6);
}
.swap {
  flex: none;
}
.summary-card {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 34px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
}
.sum-title {
  flex: none;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text);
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
.psel {
  width: 200px;
  max-width: 100%;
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
  min-width: 176px;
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
.msep {
  height: 1px;
  margin: 4px 2px;
  background: var(--border);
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
.area.out {
  user-select: text;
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
.gap8 {
  width: 8px;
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

/* 小窗（默认 420×560）：说明压成一行、预设行不换行，输入框与输出框仍各占一半（同桌面版） */
.top.mini .hint {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  line-height: 1.4;
}
.top.mini .row.wrap {
  gap: 6px;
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
</style>
