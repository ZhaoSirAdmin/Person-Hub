<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import Icon from './Icon.vue'
import { open as openDialogFile, save as saveDialog } from '@tauri-apps/plugin-dialog'
import { errText, isTauri } from '../api/client'
import { openPath } from '../api/sys'
import { isShareMode } from '../api/client'
import { downloadShared } from '../lib/share'
import { openDialog } from '../lib/dialog'
import { comboFromEvent, prettyCombo } from '../lib/hotkey'
import {
  cardgenBootstrap,
  checkMissing,
  generateDoc,
  exportMapping,
  exportRecords,
  importMapping,
  saveMapping,
  saveTypes,
} from '../api/cardgen'
import { maskIdCard } from '../lib/format'
import type {
  CertType,
  GenResult,
  MappingRule,
  Person,
  ToastItem,
} from '../types'

const props = defineProps<{
  root: string
  persons: Person[]
  selected: string
  /** 设置里指定的保存位置；空 = 用程序自己的 data/export */
  exportPath?: string
  /** 打开时默认勾选的证件类型（设置里配），空 = 一个都不勾 */
  defaultTypes?: string[]
  /** 启用快捷键绑定（原版「功能」区的那一项） */
  hotkeyBind?: boolean
  /** 生成后套「姓名标题」样式的键；空 = 不按 */
  titleKeyName?: string
  /** 生成后套「证件名标题」样式的键；空 = 不按 */
  titleKeyCert?: string
  /** 独立模式（局域网共享页）：没有主界面可退回，所以不显示关闭按钮 */
  standalone?: boolean
}>()
const emit = defineEmits<{
  close: []
  toast: [string, ToastItem['kind']]
  'export-change': [string]
  'hotkey-bind': [boolean]
  /** 改键：field 是设置字段名，combo 是 alt+1 这种小写写法；空串 = 清除 */
  'hotkey-change': [field: 'titleKeyName' | 'titleKeyCert', combo: string]
}>()

const loading = ref(true)
const busy = ref(false)
const errorText = ref('')

const types = ref<CertType[]>([])
/** 名单里有、清单里没有的类型（不自动并入，用户自己决定补不补） */
const discovered = ref<CertType[]>([])
const rules = ref<MappingRule[]>([])
const checked = ref<Set<string>>(new Set())

const mapOpen = ref(false)
/** 映射的两种看法：列表 / 导图（原版设置里也有这两种） */
const mapView = ref<'list' | 'tree'>('list')
const manual = ref('')
const opts = reactive({
  pageBreak: true,
  hideName: false,
  fillCell: true,
  noOutline: false,
  /** 隐藏人名后留不留 1pt 空段（不留的话相邻两张表会被 Word 并成一张） */
  gapMode: 'tiny' as 'tiny' | 'none',
})

/** 默认保存位置（bootstrap 给的 data/export），设置里改过就用设置里的 */
/**
 * 「启用快捷键绑定」跟着设置走，但点一下要立刻生效 —— 存盘是异步的，
 * 不能让勾选框和下面两条键位等它。本地先改，父组件存完再同步回来。
 */
const hotkeyBind = ref(props.hotkeyBind ?? true)
watch(
  () => props.hotkeyBind,
  (v) => {
    hotkeyBind.value = v ?? true
  }
)
function onBindChange(e: Event) {
  const on = (e.target as HTMLInputElement).checked
  hotkeyBind.value = on
  emit('hotkey-bind', on)
}

/**
 * 生成后套标题样式的两个键（姓名标题 / 证件名标题）**只在「功能」区里改**，
 * 跟「启用快捷键绑定」开关挨着，不再散到设置窗口里。
 * （「插入姓名」是全局热键，跟小窗那两条一起在「设置 → 快捷键与小窗」里改。）
 */
type RecKey = 'tname' | 'tcert'
type HotkeyField = 'titleKeyName' | 'titleKeyCert'
const REC_FIELD: Record<RecKey, HotkeyField> = {
  tname: 'titleKeyName',
  tcert: 'titleKeyCert',
}
const recording = ref<RecKey | null>(null)
const titleNameShown = computed(() => (props.titleKeyName ?? '').trim())
const titleCertShown = computed(() => (props.titleKeyCert ?? '').trim())

function startRec(which: RecKey) {
  recording.value = which
}
/** 录键：按下什么就记什么（单键、组合键都行），Esc 取消 */
function onRecKey(e: KeyboardEvent) {
  if (!recording.value) return
  e.preventDefault()
  e.stopPropagation()
  if (e.key === 'Escape') {
    recording.value = null
    return
  }
  // 统一转成后端和全局热键插件都认的键名；Win 组合不用于套标题样式
  const combo = comboFromEvent(e)
  if (!combo) return
  const which = recording.value
  recording.value = null
  emit('hotkey-change', REC_FIELD[which], combo)
}
/** 清除（不按键 / 不注册） */
function clearHotkey(field: HotkeyField) {
  emit('hotkey-change', field, '')
}

const bootExport = ref('')
const outDir = computed(() => (props.exportPath ?? '').trim() || bootExport.value)

/** 结果框里的文字（原版就是一个只读文本框，检查/生成都往里写） */
const resultText = ref('')
const result = ref<GenResult | null>(null)

const typeQuery = ref('')

/** 扁平清单，不再分组。搜索只影响「看得见的那部分」，勾选与生成顺序仍按完整清单算 */
const typesShown = computed(() => {
  const q = typeQuery.value.trim().toLowerCase()
  if (!q) return types.value
  return types.value.filter((t) => t.name.toLowerCase().includes(q))
})

const checkedList = computed(() => types.value.filter((t) => checked.value.has(t.name)).map((t) => t.name))

/** 手输的一串名字：换行、空格、逗号、顿号都能当分隔（原版是一行一个） */
const manualKeys = computed(() =>
  manual.value
    .split(/[\s,，、]+/)
    .map((s) => s.trim())
    .filter(Boolean)
)

/**
 * 一个名字对应谁：先按完整文件夹名（姓名+身份证号）找，再按姓名精确找。
 * 规则照原《人员管理系统》——它就是 `证件位置.join(输入的名字)`，
 * 输入什么就找哪个文件夹；我们的文件夹固定叫「姓名+身份证号」，所以补一层按姓名精确匹配。
 * 不做「包含」匹配：输「张」不该把张姓全拉进来。
 */
function personOf(key: string) {
  return (
    props.persons.find((p) => p.dirName === key) ??
    props.persons.find((p) => p.name === key) ??
    null
  )
}

/** 手输里对不上名单的名字（对不上的会被跳过，得让用户看见，不能默默少人） */
const manualMiss = computed(() => manualKeys.value.filter((k) => !personOf(k)))

/** 重名：只输姓名时对上好几个人，只能取第一个，得提醒一句 */
const manualDup = computed(() => {
  const out: string[] = []
  for (const k of manualKeys.value) {
    if (k.includes('+')) continue
    const hits = props.persons.filter((p) => p.name === k)
    if (hits.length > 1) out.push(`${k}（${hits.length} 人）`)
  }
  return out
})

const dirs = computed(() => {
  const out: string[] = []
  for (const k of manualKeys.value) {
    const p = personOf(k)
    if (p && !out.includes(p.dirName)) out.push(p.dirName)
  }
  return out
})

/** 一次最多 500 人：每张图都进内存，再多容易卡住（跟 cardgen.rs 的 MAX_PEOPLE 保持一致） */
const MAX_PEOPLE = 500
const tooMany = computed(() => dirs.value.length > MAX_PEOPLE)

function toggle(name: string) {
  const s = new Set(checked.value)
  if (s.has(name)) s.delete(name)
  else s.add(name)
  checked.value = s
}

function pickVisible() {
  const s = new Set(checked.value)
  for (const t of typesShown.value) s.add(t.name)
  checked.value = s
}

function clearAll() {
  checked.value = new Set()
}

/* ------------------------------ 映射 ------------------------------ */

function parseList(raw: string): string[] {
  return (raw ?? '')
    .replace(/，/g, ',')
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean)
}

/** 把显示名相同的来源类型并到一组，用于分支展示 */
/* ------------------------------ 类型顺序 ------------------------------ */

/** 拖拽中的类型名、当前悬停的目标行 */
const dragName = ref('')
const dropOver = ref('')
/** 双击改序号时的小输入框 */
const orderEditing = ref<{ name: string; value: string } | null>(null)

/** 拖到某一行上：把它挪到那一行的位置 */
/** 拖到某一行上：把它挪到那一行的位置（网页端不让改顺序：改的是主机上的配置） */
function dropOn(target: string) {
  dropOver.value = ''
  if (props.standalone) return
  const from = types.value.findIndex((t) => t.name === dragName.value)
  const to = types.value.findIndex((t) => t.name === target)
  dragName.value = ''
  if (from < 0 || to < 0 || from === to) return
  const arr = [...types.value]
  const [item] = arr.splice(from, 1)
  arr.splice(to, 0, item)
  types.value = arr
  void saveTypes(arr).catch(() => {})
}

/** 双击：就地输序号，回车把它插到那个位置（跟原版双击序号改序一致） */
function startOrder(t: { name: string }) {
  if (props.standalone) return
  const i = types.value.findIndex((x) => x.name === t.name) + 1
  orderEditing.value = { name: t.name, value: String(i) }
}

function applyOrder() {
  const ed = orderEditing.value
  orderEditing.value = null
  if (!ed) return
  const want = Number.parseInt(ed.value, 10)
  if (!Number.isFinite(want)) return
  const from = types.value.findIndex((t) => t.name === ed.name)
  const to = Math.min(Math.max(want - 1, 0), types.value.length - 1)
  if (from < 0 || from === to) return
  const arr = [...types.value]
  const [item] = arr.splice(from, 1)
  arr.splice(to, 0, item)
  types.value = arr
  void saveTypes(arr).catch(() => {})
}

function branches(rule: MappingRule) {
  const froms = parseList(rule.from)
  const texts = parseList(rule.fromText)
  const out: { text: string; sources: string[] }[] = []
  froms.forEach((s, i) => {
    const text = texts[i] ?? ''
    const hit = text ? out.find((g) => g.text === text) : undefined
    if (hit) hit.sources.push(s)
    else out.push({ text, sources: [s] })
  })
  return out
}

/** 添加/编辑映射都在独立小窗里做；index = -1 表示新增 */
async function openRule(index: number) {
  const r = await openDialog<{ rule: MappingRule }>('mapping', {
    initial: index >= 0 ? rules.value[index] : null,
    types: types.value,
  })
  if (!r?.rule) return
  const next = [...rules.value]
  if (index >= 0) next[index] = r.rule
  else next.push(r.rule)
  rules.value = next
  await persistMapping()
}

function addRule() {
  void openRule(-1)
}

function editRule(i: number) {
  void openRule(i)
}

async function removeRule(i: number) {
  const next = rules.value.filter((_, k) => k !== i)
  rules.value = next
  await persistMapping()
}

async function persistMapping() {
  try {
    await saveMapping(rules.value)
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

/* ------------------------------ 类型管理 ------------------------------ */

/** 类型管理也开独立小窗：小窗里改完点保存，把最终清单带回来 */
async function openTypeDialog() {
  const r = await openDialog<{ types: CertType[] }>('types', {
    root: props.root,
    types: types.value,
    discovered: discovered.value,
  })
  if (!r?.types) return
  types.value = r.types
  // 已经补进清单的就不用再提示「补入」了，没补的继续留着
  const known = new Set(types.value.map((t) => t.name))
  discovered.value = discovered.value.filter((t) => !known.has(t.name))
  // 改过名字后，勾选集合里的旧名字要跟着清掉，否则会带着不存在的类型去生成
  const alive = new Set(types.value.map((t) => t.name))
  checked.value = new Set([...checked.value].filter((n) => alive.has(n)))
  try {
    await saveTypes(types.value)
    emit('toast', '证件类型已保存', 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

/* ------------------------------ Excel 互通 ------------------------------ */

async function pickSave(defaultName: string): Promise<string | null> {
  if (!isTauri()) return `D:////示例数据////${defaultName}`
  const p = await saveDialog({
    defaultPath: defaultName,
    filters: [{ name: 'Excel 表格', extensions: ['xlsx'] }],
  })
  return typeof p === 'string' ? p : null
}

async function pickXlsx(): Promise<string | null> {
  if (!isTauri()) return 'D:////示例数据////导入.xlsx'
  const p = await openDialogFile({
    multiple: false,
    directory: false,
    filters: [{ name: 'Excel 表格', extensions: ['xlsx', 'xls'] }],
  })
  return typeof p === 'string' ? p : null
}

async function doExportMapping() {
  const p = await pickSave('映射规则.xlsx')
  if (!p) return
  try {
    const n = await exportMapping(p)
    emit('toast', `已导出 ${n} 条映射`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

async function doImportMapping() {
  const p = await pickXlsx()
  if (!p) return
  try {
    const list = await importMapping(p)
    rules.value = list
    emit('toast', `已导入 ${list.length} 条映射（已保存）`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

async function doExportRecords() {
  const p = await pickSave('生成记录.xlsx')
  if (!p) return
  try {
    const n = await exportRecords(p)
    emit('toast', n ? `已导出 ${n} 条生成记录` : '还没有生成记录', n ? 'ok' : 'info')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  }
}

/* ------------------------------ 检查 / 生成 ------------------------------ */

async function doCheck() {
  if (!checkedList.value.length) {
    emit('toast', '先勾几个证件类型', 'bad')
    return
  }
  if (!dirs.value.length) {
    emit('toast', '没有要生成的人', 'bad')
    return
  }
  busy.value = true
  try {
    const rows = await checkMissing(props.root, dirs.value, checkedList.value)
    // 结果文本照原版排版：【不存在的文件夹】/【缺失证件情况】，一人一段
    const lines: string[] = []
    const gone = manualMiss.value
    if (gone.length) {
      lines.push('【不存在的文件夹】')
      for (const n of gone) lines.push(`- ${n}`)
    }
    const bad = rows.filter((r) => r.missing.length)
    if (bad.length) {
      if (lines.length) lines.push('')
      lines.push('【缺失证件情况】')
      for (const r of bad) {
        lines.push('')
        lines.push(`${r.name} 缺少以下证件：`)
        for (const m of r.missing) lines.push(`- ${m}`)
      }
    }
    resultText.value = lines.length ? lines.join('\n') : '所有选中的证件都齐全，没有发现问题。'
    const badCount = bad.length
    emit('toast', badCount ? `${badCount} 个人有缺项` : '全都齐了', badCount ? 'info' : 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  } finally {
    busy.value = false
  }
}

async function doGenerate() {
  if (!checkedList.value.length) {
    emit('toast', '先勾几个证件类型', 'bad')
    return
  }
  if (!dirs.value.length) {
    emit('toast', '没有要生成的人', 'bad')
    return
  }
  busy.value = true
  result.value = null
  try {
    result.value = await generateDoc(
      props.root,
      dirs.value,
      checkedList.value,
      rules.value,
      { ...opts },
      (props.exportPath ?? '').trim() || undefined
    )
    const r = result.value
    const lines: string[] = [
      `已生成：${r.path}`,
      `${r.people} 人 · ${r.images} 张图`,
    ]
    if (r.skipped.length) lines.push(`没图跳过 ${r.skipped.length} 人：${r.skipped.join('、')}`)
    if (r.note) lines.push(r.note)
    resultText.value = lines.join('\n')
    emit('toast', `已生成：${r.people} 人 / ${r.images} 张图`, 'ok')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  // 录键要用捕获阶段，不然会被输入框之类的先吃掉
  window.addEventListener('keydown', onRecKey, true)
  try {
    const b = await cardgenBootstrap(props.root)
    types.value = b.types
    discovered.value = b.discovered
    rules.value = b.mapping
    bootExport.value = b.exportDir
    // 浏览器预览：?map=tree 直接展开导图（共享页不给开：映射是主机配置，网页端只能看和生成）
    if (!props.standalone && new URLSearchParams(location.search).get('map') === 'tree') {
      mapOpen.value = true
      mapView.value = 'tree'
    }
    // 默认勾选由设置决定；没配就一个都不勾
    const want = props.defaultTypes ?? []
    const s = new Set<string>()
    for (const n of want) if (b.types.some((t) => t.name === n)) s.add(n)
    checked.value = s
  } catch (e) {
    errorText.value = errText(e)
  } finally {
    loading.value = false
  }
})

onUnmounted(() => {
  window.removeEventListener('keydown', onRecKey, true)
})
</script>

<template>
  <div class="gen">
    <header class="ghead">
      <div class="t">
        <Icon name="file" :size="15" />
        <b>证件处理</b>
        <span class="hint">选类型 → 定映射 → 出 Word</span>
      </div>
      <div class="grow" />
      <span v-if="!root" class="hint is-bad">还没选名单目录，点右上角关闭回人员列表选一个</span>
      <span class="hint" :class="{ 'is-bad': tooMany }">
        将生成 {{ dirs.length }} 人 · {{ checkedList.length }} 个类型{{ tooMany ? ' · 超过 500，请分批' : '' }}
      </span>
      <button v-if="!standalone" class="icon-btn" title="关闭" @click="emit('close')">
        <Icon name="x" :size="16" />
      </button>
    </header>

    <div v-if="loading" class="state">正在读取证件类型…</div>
    <div v-else-if="errorText" class="state bad">{{ errorText }}</div>
    <div v-else class="body">
      <!-- 左：证件类型 -->
      <aside class="col types">
        <div class="colhd">
          <span>证件类型</span>
          <span class="n">{{ checkedList.length }}/{{ types.length }}</span>
          <button v-if="!standalone" class="btn btn-sm" @click="openTypeDialog">管理</button>
        </div>
        <div class="tsearch">
          <Icon name="search" :size="13" class="sicon" />
          <input v-model="typeQuery" class="input" placeholder="搜索证件类型" />
          <button v-if="typeQuery" class="cls" title="清除搜索" @click="typeQuery = ''">
            <Icon name="x" :size="12" />
          </button>
        </div>
        <div class="tbar">
          <span class="hint">已选 {{ checkedList.length }} / {{ types.length }}</span>
          <div class="grow" />
          <button class="tlink" @click="pickVisible">
            {{ typeQuery.trim() ? '选中结果' : '全选' }}
          </button>
          <button class="tlink" @click="clearAll">清空</button>
        </div>
        <div class="scroll-y list">
          <label
            v-for="t in typesShown"
            :key="t.name"
            class="trow"
            :class="{ lifting: dragName === t.name }"
            :draggable="!standalone"
            @dragstart="dragName = t.name"
            @dragend="dragName = ''"
            @dragover.prevent="dropOver = t.name"
            @dragleave="dropOver = ''"
            @drop.prevent="dropOn(t.name)"
            @dblclick="startOrder(t)"
          >
            <input
              type="checkbox"
              :checked="checked.has(t.name)"
              @change="toggle(t.name)"
              @click.stop
            />
            <span v-if="orderEditing?.name === t.name" class="orderbox">
              <input
                v-model="orderEditing.value"
                class="orderinput"
                inputmode="numeric"
                @click.stop
                @keyup.enter="applyOrder()"
                @keyup.esc="orderEditing = null"
                @blur="applyOrder()"
              />
            </span>
            <span
              v-else
              class="tn ellipsis"
              :title="standalone ? t.name : `${t.name}（拖动可调顺序，双击改序号）`"
            >
              {{ t.name }}
            </span>
            <span class="ord" :title="'第 ' + (types.findIndex((x) => x.name === t.name) + 1) + ' 位'">
              {{ types.findIndex((x) => x.name === t.name) + 1 }}
            </span>
          </label>
          <p v-if="!types.length" class="hint" style="padding: 8px">还没有证件类型</p>
          <p v-else-if="!typesShown.length" class="hint" style="padding: 8px">
            没有匹配「{{ typeQuery }}」的类型
          </p>
        </div>
      </aside>

      <!-- 中：手动输入姓名（主）+ 检查结果 + 映射（折叠）
           摆法照原《人员管理系统》的「证件处理」：标题 → 一行一个姓名的输入框 → 检查缺失证件
           → 结果框（只读）→ 生成记录；找不到的人跳过并列出来，输入框空着不许生成。 -->
      <section class="col mid">
        <div class="manual-mid">
          <div class="mhd">
            <label class="field-label-lg">手动输入姓名（每行一个姓名）</label>
            <div class="grow" />
            <span v-if="manualMiss.length" class="chip is-bad">找不到 {{ manualMiss.length }}</span>
            <span v-else-if="dirs.length" class="chip is-ok">{{ dirs.length }} 人对上</span>
          </div>

          <textarea
            v-model="manual"
            class="input area names"
            placeholder="例：&#10;张三&#10;李四"
            spellcheck="false"
          />

          <button class="btn block btn-primary" :disabled="busy || !dirs.length" @click="doCheck">
            <Icon name="search" :size="13" />检查缺失证件
          </button>

          <!-- 结果框：原版就是一个只读文本框，检查完把结果写进去 -->
          <textarea
            class="input area result"
            readonly
            :value="resultText"
            placeholder="操作结果将显示在这里…"
          />

          <button
            class="btn block block-lg btn-ok"
            :disabled="busy || tooMany || !dirs.length || !checkedList.length"
            @click="doGenerate"
          >
            <span v-if="busy" class="spin" />
            <Icon v-else name="file" :size="13" />{{ busy ? '正在拼 Word…' : '生成记录' }}
          </button>

          <p v-if="manualMiss.length" class="hint is-bad">
            名单目录里没有这 {{ manualMiss.length }} 个名字：{{ manualMiss.slice(0, 6).join('、')
            }}{{ manualMiss.length > 6 ? '…' : '' }}
          </p>
          <p v-else-if="manualDup.length" class="hint is-warn">
            重名：{{ manualDup.join('、') }}，只会取第一个；要精确就填「姓名+身份证号」
          </p>
          <p v-else-if="tooMany" class="hint is-bad">超过 500 人，请分批</p>
        </div>

        <!-- 映射规则：从底部那条挪到右栏按钮，点开是浮层 -->
        <div v-if="mapOpen && !standalone" class="mapsheet" @click.self="mapOpen = false">
          <div class="mpanel">
            <div class="maphead">
              <Icon name="swap" :size="14" class="mchev" />
              <span class="mt">映射规则</span>
              <span class="hint">{{ rules.length }} 条 · 决定文档里的名字与排版</span>
              <div class="grow" />
              <div class="viewseg">
                <button :class="{ on: mapView === 'list' }" @click="mapView = 'list'">列表</button>
                <button :class="{ on: mapView === 'tree' }" @click="mapView = 'tree'">导图</button>
              </div>
              <button class="icon-btn" title="导出映射到 Excel" @click="doExportMapping">
                <Icon name="download" :size="13" />
              </button>
              <button class="icon-btn" title="从 Excel 导入映射" @click="doImportMapping">
                <Icon name="upload" :size="13" />
              </button>
              <button class="btn btn-sm btn-primary" @click="addRule">
                <Icon name="plus" :size="13" />添加
              </button>
              <button class="icon-btn" title="关闭" @click="mapOpen = false">
                <Icon name="x" :size="14" />
              </button>
            </div>
            <div class="mbody">
          <!-- 导图：左边一排来源类型，右边是文档里显示的名字 -->
              <div v-if="mapView === 'tree'" class="scroll-y mind">
            <div v-for="(r, i) in rules" :key="i" class="mcard">
              <div class="mtitle">
                <span class="chip" :class="r.layout === 'row' ? 'is-info' : ''">
                  {{ r.layout === 'row' ? '横向并排' : '纵向排列' }}
                </span>
                <span class="hint">第 {{ i + 1 }} 条</span>
              </div>
              <div v-for="(b, k) in branches(r)" :key="k" class="mbranch">
                <div class="msrc">
                  <span v-for="src in b.sources" :key="src" class="mchip">{{ src }}</span>
                </div>
                <span class="mconn" />
                <div class="mdst">{{ b.text || '（未命名）' }}</div>
              </div>
            </div>
            <p v-if="!rules.length" class="hint" style="padding: 10px">没有映射规则时，证件按原名作为标题</p>
          </div>

              <div v-else class="scroll-y rules">
            <div v-for="(r, i) in rules" :key="i" class="rule">
              <div class="rmeta">
                <span class="chip" :class="r.layout === 'row' ? 'is-info' : ''">
                  {{ r.layout === 'row' ? '横向并排' : '纵向排列' }}
                </span>
                <span class="hint">{{ parseList(r.from).length }} 个类型</span>
                <div class="grow" />
                <button class="icon-btn" title="编辑" @click="editRule(i)">
                  <Icon name="pencil" :size="13" />
                </button>
                <button class="icon-btn is-danger" title="删除" @click="removeRule(i)">
                  <Icon name="trash" :size="13" />
                </button>
              </div>
              <div v-for="(b, k) in branches(r)" :key="k" class="branch">
                <div class="srcs">
                  <span v-for="s in b.sources" :key="s" class="src">{{ s }}</span>
                </div>
                <span class="arrow">→</span>
                <span class="dst">{{ b.text || '（未命名）' }}</span>
              </div>
            </div>
            <div v-if="!rules.length" class="rule empty">
              没有映射规则时，证件按原名作为标题。加一条能把「身份证正面/背面」合成「身份证」。
            </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      <!-- 右：生成 -->
      <aside class="col ops">
        <div class="colhd"><span>生成设置</span></div>
        <div class="scroll-y list">
          <div class="sect">
            <label class="field-label">版式</label>
            <label class="chk"><input v-model="opts.pageBreak" type="checkbox" />每个人另起一页</label>
            <label class="chk"><input v-model="opts.hideName" type="checkbox" />隐藏姓名与类型标题（只留图）</label>
            <label class="chk">
              <input v-model="opts.noOutline" type="checkbox" />
              <span>汉字不使用大纲格式<span class="hint-inline">（导航窗格里不出现姓名）</span></span>
            </label>
            <div v-if="opts.hideName" class="gap-opts">
              <span class="hint">隐藏人名后的间距</span>
              <label class="chk"><input v-model="opts.gapMode" type="radio" value="tiny" />保留极小间距</label>
              <label class="chk"><input v-model="opts.gapMode" type="radio" value="none" />完全去掉</label>
            </div>
            <label class="chk"><input v-model="opts.fillCell" type="checkbox" />小图放大到铺满格子</label>
          </div>


          <!-- 映射规则和快捷键绑定都是主机侧的管理项，网页（局域网共享页）上不给 -->
          <div v-if="!standalone" class="sect">
            <label class="field-label">映射</label>
            <button class="mapbtn" @click="mapOpen = true">
              <Icon name="swap" :size="13" />
              <span>映射规则</span>
              <span class="mn">{{ rules.length }}</span>
            </button>
            <p class="hint">决定文档里证件名怎么写、几张图并排还是竖排。</p>
          </div>

          <div v-if="!standalone" class="sect">
            <label class="field-label">功能</label>
            <label class="chk">
              <input
                type="checkbox"
                :checked="hotkeyBind"
                @change="onBindChange"
              />
              启用快捷键绑定
            </label>

            <!-- 没启用就不显示这两条键位，勾上才出来 -->
            <div v-if="hotkeyBind" class="keylist">
              <div class="krow">
                <span class="klabel" title="生成后把「姓名」那一级标题套成你在 WPS / Word 里绑好的样式">姓名标题</span>
                <button
                  class="kcap"
                  :class="{ rec: recording === 'tname', empty: !titleNameShown && recording !== 'tname' }"
                  :title="recording === 'tname' ? '按下要用的键，Esc 取消' : '点这里改键（单键、组合键都行，比如 Alt+1）'"
                  @click="startRec('tname')"
                >
                  {{ recording === 'tname' ? '按下新键…' : titleNameShown ? prettyCombo(titleNameShown) : '未绑定' }}
                </button>
                <button
                  v-if="titleNameShown"
                  class="kclear"
                  title="清除（不按这个键）"
                  @click="clearHotkey('titleKeyName')"
                >
                  ×
                </button>
              </div>
              <div class="krow">
                <span class="klabel" title="生成后把「证件名」那一级标题套成你绑好的样式">证件名标题</span>
                <button
                  class="kcap"
                  :class="{ rec: recording === 'tcert', empty: !titleCertShown && recording !== 'tcert' }"
                  :title="recording === 'tcert' ? '按下要用的键，Esc 取消' : '点这里改键（单键、组合键都行，比如 Alt+2）'"
                  @click="startRec('tcert')"
                >
                  {{ recording === 'tcert' ? '按下新键…' : titleCertShown ? prettyCombo(titleCertShown) : '未绑定' }}
                </button>
                <button
                  v-if="titleCertShown"
                  class="kclear"
                  title="清除（不按这个键）"
                  @click="clearHotkey('titleKeyCert')"
                >
                  ×
                </button>
              </div>
            </div>
          </div>

          <div v-if="result" class="sect ok">
            <div class="okhd"><Icon name="check" :size="14" />已生成</div>
            <p class="hint">{{ result.people }} 人 · {{ result.images }} 张图</p>
            <p class="path mono ellipsis" :title="result.path">{{ result.path }}</p>
            <div class="row2">
              <button
                v-if="isShareMode()"
                class="btn btn-sm"
                @click="downloadShared(result.path).catch((e) => emit('toast', errText(e), 'bad'))"
              >
                <Icon name="download" :size="13" />下载到本机
              </button>
              <button v-else class="btn btn-sm" @click="openPath(result.path)">
                <Icon name="folder" :size="13" />打开位置
              </button>
              <button v-if="!standalone" class="btn btn-sm" @click="doExportRecords">
                <Icon name="download" :size="13" />生成记录
              </button>
            </div>
            <p v-if="result.note" class="hint is-warn">{{ result.note }}</p>
            <p v-if="result.skipped.length" class="hint is-warn">
              {{ result.skipped.length }} 个人没有任何选中的证件，已跳过
            </p>
          </div>
        </div>
      </aside>
    </div>

  </div>
</template>

<style scoped>
/* 映射的「列表 / 导图」切换 */
.viewseg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-mini);
  background: var(--field);
}
.viewseg button {
  height: 20px;
  padding: 0 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  cursor: pointer;
}
.viewseg button.on {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  color: var(--text);
}

/* 导图：左来源、右目标，中间一条线 */
.mind {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
}
.mcard {
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  padding: 8px 10px;
  background: var(--card);
}
.mtitle {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
}
.mbranch {
  display: flex;
  align-items: center;
  gap: 0;
  min-height: 26px;
}
.msrc {
  display: flex;
  flex-direction: column;
  gap: 3px;
  align-items: flex-end;
  flex: none;
  max-width: 45%;
}
.mchip {
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: var(--field);
  color: var(--text-sub);
  font-size: 11px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mconn {
  flex: none;
  width: 26px;
  height: 1px;
  margin: 0 3px;
  background: var(--border-hi);
  position: relative;
}
.mconn::after {
  content: '';
  position: absolute;
  right: 0;
  top: -2px;
  border-left: 5px solid var(--border-hi);
  border-top: 2.5px solid transparent;
  border-bottom: 2.5px solid transparent;
}
.mdst {
  flex: 1;
  min-width: 0;
  padding: 3px 10px;
  border-radius: var(--radius-mini);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.gen {
  position: absolute;
  inset: 0;
  z-index: 55;
  display: flex;
  flex-direction: column;
  background: var(--bg);
}
.ghead {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
  height: calc(var(--titlebar-h) + 8px);
  padding: 0 var(--pad);
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
.ghead .t {
  display: flex;
  align-items: center;
  gap: 8px;
}
.ghead b {
  font-size: 14px;
}
.grow {
  flex: 1;
}
.state {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--text-sub);
  font-size: var(--fs-sm);
}
.state.bad {
  color: var(--danger);
}

.body {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: 1px;
  background: var(--border);
}
.col {
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--bg);
}
.types {
  width: 260px;
  flex: none;
}
.mid {
  flex: 1;
  min-width: 0;
}
.ops {
  width: 320px;
  flex: none;
}
.colhd {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px var(--pad);
  border-bottom: 1px solid var(--border);
  font-size: var(--fs);
  color: var(--text-sub);
}
.colhd .n {
  color: var(--text-dim);
}

/* 人员来源：名单里勾选 / 手动输入 */
.srcseg {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
}
.srcseg button {
  height: 22px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  cursor: pointer;
  transition: background 0.14s, color 0.14s, border-color 0.14s;
}
.srcseg button:hover {
  color: var(--text);
}
.srcseg button.on {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  color: var(--text);
}

/* 手动输入：整栏就是一个输入框 */
.manual-mid {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
}
.manual-mid .mhd {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
}
/* 中列照原版排：姓名框（高）→ 检查 → 结果框（矮、只读）→ 生成 */
.manual-mid .names {
  flex: 3;
}
.manual-mid .result {
  flex: 2;
  color: var(--text-sub);
  cursor: default;
}
.manual-mid .area {
  min-height: 0;
  resize: none;
  padding: 10px;
  font-family: var(--font-mono);
  font-size: var(--fs);
  line-height: 1.8;
}
/* 只负责撑满 + 高度，颜色一律交给 .btn-primary / .btn-ok / .btn 自己决定。
   以前这里写了 background/border-color，权重和 .btn-primary 一样、加载又更晚，
   把主按钮的蓝色渐变整块盖掉了 —— 别再往这里加颜色。 */
.block {
  width: 100%;
  height: calc(var(--ctl-h) + 2px);
  justify-content: center;
}
/* 生成记录照 V1.0 放大一档：更高、圆角更大、字更大 */
.block-lg {
  height: calc(var(--ctl-h) + 10px);
  border-radius: var(--radius-box);
  font-size: calc(var(--fs) + 1px);
}
.list {
  flex: 1;
  min-height: 0;
  padding: 8px;
}
/* 类型行：序号 + 名字，可拖动排序 */
.trow .ord {
  flex: none;
  min-width: 18px;
  text-align: right;
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.trow.lifting {
  opacity: 0.4;
}
.trow:hover .ord {
  color: var(--text-sub);
}
.orderbox {
  flex: 1;
  min-width: 0;
}
.orderinput {
  width: 64px;
  height: 22px;
  padding: 0 6px;
  border: 1px solid var(--accent);
  border-radius: var(--radius-mini);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs-sm);
  outline: none;
}

/* 类型列表（扁平，不分组） */

/* 类型搜索：固定在列表上方，不跟着滚，也不压住列表 */
.tsearch {
  position: relative;
  flex: none;
  display: flex;
  align-items: center;
  border-bottom: 1px solid var(--border);
}
.tsearch .input {
  border: 0;
  background: transparent;
  padding-left: 28px;
  padding-right: 26px;
  font-size: var(--fs-sm);
  height: 30px;
}
.tsearch .sicon {
  position: absolute;
  left: 9px;
  color: var(--text-dim);
  pointer-events: none;
}
.tsearch .cls {
  position: absolute;
  right: 6px;
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.tsearch .cls:hover {
  background: var(--card-hi);
  color: var(--text);
}
.tbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 2px 10px;
  border-bottom: 1px solid var(--border);
  background: color-mix(in srgb, var(--panel) 60%, transparent);
}
.tlink {
  border: 0;
  background: transparent;
  color: var(--accent);
  font-size: var(--fs-sm);
  cursor: pointer;
  padding: 2px 4px;
  border-radius: 4px;
}
.tlink:hover {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.trow {
  font-size: var(--fs);
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 4px 6px;
  border-radius: var(--radius-mini);
  cursor: pointer;
  font-size: var(--fs);
  color: var(--text-sub);
}
.trow:hover {
  background: var(--card);
  color: var(--text);
}
input[type='checkbox'],
input[type='radio'] {
  accent-color: var(--accent);
  margin: 0;
  flex: none;
}
.tn {
  min-width: 0;
}

/* 中列：人员清单 */
.pbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
}
.psearch {
  position: relative;
  flex: 1;
  min-width: 0;
}
.psearch .input {
  padding-left: 28px;
  font-size: var(--fs-sm);
}
.sicon {
  position: absolute;
  left: 8px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--text-dim);
  pointer-events: none;
}
.plist {
  flex: 1;
  min-height: 0;
  padding: 4px 0;
}
.prow {
  display: grid;
  grid-template-columns: 18px minmax(58px, 92px) minmax(120px, 1fr) 52px 54px;
  align-items: center;
  gap: 8px;
  padding: 4px 10px;
  font-size: var(--fs);
  color: var(--text-sub);
  cursor: pointer;
  border-left: 2px solid transparent;
}
.prow:hover {
  background: var(--card);
}
.prow.on {
  color: var(--text);
  border-left-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 8%, transparent);
}
.prow .nm {
  font-weight: 500;
  color: var(--text);
}
.prow .pid {
  color: var(--text-dim);
}
.prow .pc {
  color: var(--text-dim);
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.prow .chip {
  justify-self: end;
}

/* 映射折叠区 */
/* 映射规则浮层：点右栏按钮才出来 */
.mapsheet {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: grid;
  place-items: center;
  padding: 24px;
  background: color-mix(in srgb, #000 55%, transparent);
}
.mpanel {
  width: min(860px, 100%);
  max-height: 82vh;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--window-border);
  border-radius: 14px;
  background: var(--bg);
  box-shadow: 0 18px 60px color-mix(in srgb, #000 45%, transparent);
  overflow: hidden;
}
.maphead {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
.maphead .mt {
  font-size: var(--fs);
  color: var(--text);
  font-weight: 600;
}
.mchev {
  color: var(--accent);
}
.mbody {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  display: flex;
}
.mbody > .mind,
.mbody > .rules {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}
.rules {
  padding: 10px;
  min-height: 0;
}

/* 映射卡片 */
.rule {
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
  padding: 8px 10px 10px;
  margin-bottom: 8px;
}
.rule.empty {
  color: var(--text-dim);
  font-size: var(--fs-sm);
  line-height: 1.7;
  background: transparent;
  border-style: dashed;
}
.rmeta {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
}
.branch {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 2px 0;
  min-width: 0;
}
.srcs {
  display: flex;
  flex-direction: column;
  gap: 3px;
  flex: none;
  max-width: 46%;
}
.src {
  border: 1px solid var(--border);
  background: var(--field);
  border-radius: var(--radius-mini);
  padding: 2px 7px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.arrow {
  color: var(--text-dim);
  flex: none;
}
.dst {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  color: var(--text);
  border-radius: var(--radius-ctl);
  padding: 4px 10px;
  font-size: var(--fs-sm);
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* 右栏 */
.sect {
  padding: 10px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.sect:last-child {
  border-bottom: 0;
}
/* 右栏里的「映射规则」按钮：整条可点，右边带条数 */
.mapbtn {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs);
  cursor: pointer;
  transition: border-color 0.14s, background 0.14s;
}
.mapbtn:hover {
  border-color: color-mix(in srgb, var(--accent) 60%, var(--border));
  background: color-mix(in srgb, var(--accent) 10%, var(--field));
}
.mapbtn svg {
  color: var(--text-dim);
}
.mapbtn:hover svg {
  color: var(--accent);
}
.mapbtn .mn {
  margin-left: auto;
  min-width: 20px;
  height: 18px;
  padding: 0 6px;
  border-radius: 9px;
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  color: var(--text);
  font-size: 11px;
  line-height: 18px;
  text-align: center;
}

.chk {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  cursor: pointer;
}
.hint-inline {
  color: var(--text-dim);
  font-size: var(--fs-sm);
}
/* 快捷键两条：名称 + 键帽（右边可带一个清除 ×）。没勾「启用快捷键绑定」时整块不显示 */
.keylist {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 8px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--card) 55%, transparent);
}
.krow {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.klabel {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.kcap {
  flex: none;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--border-hi);
  border-bottom-width: 2px;
  border-radius: 7px;
  background: var(--card-hi);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  letter-spacing: 0.03em;
  cursor: pointer;
  transition: border-color 0.14s, color 0.14s, background 0.14s, transform 0.08s;
}
.kcap:hover {
  border-color: color-mix(in srgb, var(--accent) 70%, var(--border-hi));
  color: var(--accent);
}
.kcap:active {
  transform: translateY(1px);
  border-bottom-width: 1px;
}
.kcap.empty {
  border-style: dashed;
  color: var(--text-dim);
  font-family: inherit;
  letter-spacing: 0;
}
.kcap.rec {
  border-color: var(--accent);
  border-style: solid;
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--text);
  font-family: inherit;
}
.kclear {
  flex: none;
  border: 0;
  background: transparent;
  color: var(--text-dim);
  font-size: 14px;
  line-height: 1;
  padding: 4px 5px;
  border-radius: 6px;
  cursor: pointer;
}
.kclear:hover {
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 14%, transparent);
}
/* 隐藏人名后的间距：只在勾了「隐藏姓名」时才出现 */
.gap-opts {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 0 2px 14px;
  border-left: 2px solid var(--border);
  margin-left: 4px;
}
.area {
  height: auto;
  padding: 6px 10px;
  resize: vertical;
  line-height: 1.6;
}
.row2 {
  display: flex;
  gap: 8px;
}
.row2 .btn {
  flex: 1;
}
.miss,
.missbox {
  flex: none;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  padding: 8px;
  background: var(--card);
}
/* 中列底部：检查 / 生成 */
.midfoot {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-top: 1px solid var(--border);
}
.spin {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  border: 2px solid var(--border-hi);
  border-top-color: var(--accent);
  animation: spin 0.8s linear infinite;
  display: inline-block;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.mhd {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  margin-bottom: 6px;
}
.mlist {
  max-height: 180px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.mrow {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-sm);
}
.mn {
  flex: none;
  width: 64px;
  color: var(--text);
}
.mhd .bad {
  color: var(--danger);
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  min-width: 0;
}
.sect.ok {
  border: 1px solid color-mix(in srgb, var(--ok) 40%, var(--border));
  border-radius: var(--radius-box);
  padding: 10px;
  background: color-mix(in srgb, var(--ok) 8%, transparent);
  align-items: flex-start;
}
.okhd {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--ok);
  font-size: var(--fs-sm);
  font-weight: 600;
}
.path {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  max-width: 100%;
}

code {
  font-family: var(--font-mono);
  color: var(--text);
  background: var(--card-hi);
  padding: 0 4px;
  border-radius: 4px;
}
/* 手机上（局域网共享页常见）：三栏横排会挤成一条线，改成上下摞，整页可滚 */
@media (max-width: 860px) {
  .gen {
    position: static;
    height: auto;
    min-height: 100%;
    overflow-y: auto;
  }
  .gen .body {
    flex-direction: column;
    gap: 1px;
  }
  .gen .types,
  .gen .ops {
    width: auto;
    flex: none;
  }
  .gen .mid {
    min-height: 70vh;
  }
  .gen .typelist {
    max-height: 34vh;
  }
}

</style>
