<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { open, save } from '@tauri-apps/plugin-dialog'

import TitleBar from './components/TitleBar.vue'
import ModuleNav from './components/ModuleNav.vue'
import SideBar from './components/SideBar.vue'
import PersonTable from './components/PersonTable.vue'
import PersonDetail from './components/PersonDetail.vue'
import CardGen from './components/CardGen.vue'
import ShareList from './components/ShareList.vue'
import Intake from './components/Intake.vue'
import FileScanner from './components/tools/FileScanner.vue'
import FolderCreator from './components/tools/FolderCreator.vue'
import OutlineReader from './components/tools/OutlineReader.vue'
import SheetNames from './components/tools/SheetNames.vue'
import ColumnCompare from './components/tools/ColumnCompare.vue'
import ColumnSplit from './components/tools/ColumnSplit.vue'
import NewlineReplace from './components/tools/NewlineReplace.vue'
import EmptyState from './components/EmptyState.vue'
import Toast from './components/Toast.vue'
import InlineHost from './components/InlineHost.vue'
import Icon from './components/Icon.vue'

import { errText, isShareMode, isTauri } from './api/client'
import {
  appInfo,
  loadSettings,
  miniHide,
  miniOpen,
  miniSetPerson,
  openPath,
  readImage,
  saveSettings,
  scanRoot,
} from './api/sys'
import { settingsOpen as openSettingsWindow } from './api/panes'
import { openDialog } from './lib/dialog'
import { createPerson, deletePerson, updatePerson } from './api/person'
import { addCert, deleteCert, renameCert, replaceCert } from './api/cert'
import {
  applyNormalize,
  batchCreate,
  exportPersonTemplate,
  parseExcel,
  planNormalize,
} from './api/tools'
import { currentWindowState, fitWindowToScreen, restoreWindow } from './lib/fit-window'
import { applyDensity, watchDensity } from './lib/density'
import { copyText } from './lib/clipboard'
import { hotkeysApply } from './api/sys'
import { applyTheme, cachedTheme, type ThemeKey } from './lib/theme'
import { safeWin } from './lib/win'
import { byName } from './lib/format'
import {
  isModuleId,
  normalizeAppGroups,
  normalizeAppOrder,
  normalizeGroupStyles,
  type ModuleId,
} from './lib/modules'
import { visibleListColumns } from './lib/listColumns'
import type {
  Cert,
  ExcelRow,
  FilterKey,
  SideFilter,
  Person,
  RenamePlanItem,
  ScanReport,
  Settings,
  ToastItem,
} from './types'

const win = safeWin()

/* ------------------------------- 状态 ------------------------------- */

const settings = ref<Settings>({ schemaVersion: 1, rootDir: '', maskId: true, theme: 'night', window: null })
const info = ref({ version: '0.1.0', dataRoot: '', portable: true })
const report = ref<ScanReport | null>(null)
const root = ref('')
const loading = ref(false)
const slowLoading = ref(false)
const scanError = ref('')
const selectedDir = ref('')
const search = ref('')
const filter = ref<FilterKey>('all')
/** 侧栏「筛选证件」多选勾的证件：全勾的都要有（同时具备） */
const certPicks = ref<string[]>([])
/** 局域网共享页（手机/平板浏览器打开）：只读。顶部两个页签：人员名单 / 证件处理 */
const shareMode = isShareMode()
/** 共享页现在看哪一块：list 只读名单（默认）/ gen 证件处理 */
const shareView = ref<'list' | 'gen'>('list')
/** 共享页宽屏（平板横屏 / 电脑浏览器）：人员名单用桌面同款布局，窄屏才用手机卡片流 */
const shareWide = ref(
  shareMode && typeof window !== 'undefined' && window.matchMedia('(min-width: 960px)').matches
)
let shareMq: MediaQueryList | null = null
function onShareMq() {
  shareWide.value = !!shareMq?.matches
}
const sortKey = ref<'name' | 'certs' | 'updated'>('name')
const maskId = ref(true)
const maximized = ref(false)
const searchEl = ref<HTMLInputElement | null>(null)

const toasts = ref<ToastItem[]>([])
let toastId = 0

const miniOn = ref(false)
/** 当前配色（8.1）：色值在 theme.css，这里只存选了哪一套 */
const themeKey = ref<ThemeKey>(cachedTheme())

/* --------------------------- 启动进哪个界面 --------------------------- */

/**
 * 左侧「功能模块」导航：11 个模块互斥，点哪个就切到哪个。
 * 顺序 / 分组 / 隐藏 / 分组背景都在设置里（应用管理），这里只记「现在停在哪个」。
 */
const viewKey = ref<ModuleId>('list')

/** 认不出来的界面 id 一律回人员名单 */
const asView = (v?: string): ModuleId => (isModuleId(v) ? v : 'list')

/** 启动时按配置把界面打开；没有名单目录也照配置进，面板里自己提示 */
function openStartView(s: Settings) {
  goView(asView((s.rememberView && s.lastView) || s.startView))
}

/**
 * 导航点一下就切过去。面板都是 v-if 挂载的，切走即卸载
 * （下次进来重新读一遍类型和映射）。
 */
function goView(v: ModuleId) {
  if (viewKey.value === v) return
  viewKey.value = v
  // 离开人员名单时把右侧详情也收起来，回来时不是「还开着上一个人」
  if (v !== 'list') selectedDir.value = ''
}

/** 导航要用的分组信息：没存过就按默认来（后端 load 时也会洗一遍） */
const navStyles = computed(() => normalizeGroupStyles(settings.value.groupStyles))
const navOrder = computed(() => normalizeAppOrder(settings.value.appOrder))
const navGroups = computed(() =>
  normalizeAppGroups(settings.value.appGroups, navStyles.value.length)
)
const navHidden = computed(() => settings.value.appHidden ?? [])

/** 人员名单表格当前要画的列：顺序 + 隐藏都在设置里配（设置 › 人员名单 › 列表列） */
const listCols = computed(() =>
  visibleListColumns(settings.value.listColumns, settings.value.listHidden)
)
/** 共享页表格列：去掉「操作」列（只读，没有编辑/删除） */
const shareCols = computed(() => listCols.value.filter((c) => c.id !== 'actions'))

/** 记「上次停在哪儿」：只在用户真的换了界面时落盘一次 */
let lastSavedView: ModuleId | null = null
watch(viewKey, (v) => {
  // 共享页是别人手机上的只读视图，别让它把本机的「上次界面」改掉
  if (shareMode) return
  if (v === lastSavedView) return
  lastSavedView = v
  void patchSettings({ lastView: v })
})

/**
 * 七个工具模块（文件扫描 / 文件夹创建 / 大纲读取 / 表名读取 / 列对比 / 分列 / 换行替换）
 * 不依赖名单目录，切过去时侧栏和人员列表都收起来，整块内容区给工具面板。
 */
const TOOL_VIEWS: ModuleId[] = [
  'scan',
  'folder',
  'outline',
  'sheets',
  'compare',
  'split',
  'newline',
]
const isToolView = computed(() => TOOL_VIEWS.includes(viewKey.value))

/* ------------------------------- 派生 ------------------------------- */

const persons = computed(() => report.value?.persons ?? [])

/** 这个人有没有某个证件（类型里带这个名字就算，如「保安员证+等级证1」算有保安员证） */
const hasCertType = (p: Person, type: string) =>
  p.types.some((t) => t.replace(/\d+$/, '').includes(type))

/** 侧栏按哪些证件生成「有 / 无」两项（设置里配，空 = 不生成） */
const sideCertTypes = computed(() => settings.value.sideCertTypes ?? ['保安员证'])

/** 侧栏筛选项：全部人员固定第一项，其余按设置拼 */
const sideFilters = computed(() => {
  const out: SideFilter[] = [{ key: 'all', label: '全部人员' }]
  if (settings.value.sideMissing ?? true) {
    out.push({ key: 'missing', label: '缺身份证', tone: 'warn' })
  }
  if (settings.value.sideIssue ?? true) {
    out.push({ key: 'issue', label: '命名 / 号码异常', tone: 'bad' })
  }
  return out
})

/** 侧栏「筛选证件」多选项：设置里勾了要显示的证件类型；多选 = 同时具备（AND） */
const certFilters = computed(() =>
  sideCertTypes.value.map((t) => ({ name: t, count: counts.value[`has:${t}`] ?? 0 }))
)

/** 点快捷筛选项：点「全部人员」= 清掉所有筛选（含证件多选） */
function pickFilter(k: FilterKey) {
  filter.value = k
  if (k === 'all') certPicks.value = []
}

function toggleCert(t: string) {
  const next = new Set(certPicks.value)
  if (next.has(t)) next.delete(t)
  else next.add(t)
  certPicks.value = [...next]
}

/**
 * 最小化 / 收进托盘时调用：清掉人员名单的临时筛选状态。
 *
 * 之前只有重启程序才会清（内存状态随进程没了）；常驻后台时窗口只是藏起来、前端没卸载，
 * 搜完一个人收托盘再打开，列表还只剩那一个人，看着像名单丢了。
 * 这里统一成「收起再打开 = 和重启一样是完整名单」：清搜索词、侧栏筛选、证件多选、选中的人。
 * 当前停在哪个模块、排序方式不算筛选，不动。
 */
function resetListView() {
  search.value = ''
  filter.value = 'all'
  certPicks.value = []
  selectedDir.value = ''
}

/** 顶部统计：按设置决定显示哪几项；人员 / 异常可以点（点了就切筛选） */
const STAT_DEFS = [
  { key: 'people', label: '人员', field: 'all', filter: 'all' as FilterKey },
  { key: 'certs', label: '证件', field: 'certs', filter: undefined },
  { key: 'issue', label: '异常', field: 'issue', filter: 'issue' as FilterKey },
] as const

const sideStats = computed(() =>
  STAT_DEFS.filter((d) => (settings.value.statItems ?? ['people', 'certs', 'issue']).includes(d.key)).map(
    (d) => ({
      key: d.key,
      label: d.label,
      value: counts.value[d.field] ?? 0,
      filter: d.filter,
      warn: d.key === 'issue' && (counts.value.issue ?? 0) > 0,
    })
  )
)

const counts = computed(() => {
  const ps = persons.value
  const out: Record<string, number> = {
    all: ps.length,
    certs: ps.reduce((n, p) => n + p.certs.length, 0),
    missing: ps.filter((p) => p.missing.length > 0).length,
    issue: ps.filter((p) => p.issues.length > 0).length,
  }
  for (const t of sideCertTypes.value) {
    out[`has:${t}`] = ps.filter((p) => hasCertType(p, t)).length
  }
  return out
})

/**
 * 搜索语法（照 Everything 那套简化）：
 *   空格 / |  → 「或」：王四 胡文明、王四 | 胡文明、王四,胡文明 都一样，命中任一就留下
 *   &         → 「且」：保安员证 & 缺身份证
 *   !词       → 排除：王 & !李
 *   * ?       → 通配：张*、11010?1990
 *   /正则/i   → 正则：/^李/、/19(6|7)\d/
 *   "带 空格"  → 整串当一个词（引号里不再拆）
 * 匹配范围：姓名、身份证号、证件类型清单。
 * 空词（比如结尾多打一个 | 或空格）直接忽略，不当成搜索条件。
 */
type QTerm = { text: string; wild: boolean }

/** 拆词：尊重双引号，空串丢掉 */
function splitTerms(raw: string): string[] {
  const out: string[] = []
  const re = /"([^"]*)"|(\S+)/g
  let m: RegExpExecArray | null
  while ((m = re.exec(raw))) {
    const t = (m[1] ?? m[2] ?? '').trim()
    if (t) out.push(t)
  }
  return out
}

function termToTest(t: QTerm): (hay: string) => boolean {
  if (t.wild) {
    // * ? 当通配符，其余按字面量（先转义再放开通配符）
    const src = t.text
      .replace(/[.+^${}()|[\]\\]/g, '\\$&')
      .replace(/\*/g, '.*')
      .replace(/\?/g, '.')
    try {
      const re = new RegExp(src, 'i')
      return (hay) => re.test(hay)
    } catch {
      /* 转不成正则就当普通词 */
    }
  }
  const low = t.text.toLowerCase()
  return (hay) => hay.includes(low)
}

const searchPlan = computed(() => {
  const raw = search.value.trim()
  const plan = {
    /** 整串写了 /正则/ 的情况 */
    re: null as RegExp | null,
    groups: [] as QTerm[][], // 组之间是「且」，组内是「或」
    nots: [] as ((hay: string) => boolean)[],
    /** 只在这种简单场景下统计「哪个名字没找到」 */
    simple: [] as string[],
  }
  if (!raw) return plan

  // 整串就是一个正则
  const whole = /^\/(.+)\/[a-z]*$/.exec(raw)
  if (whole) {
    try {
      plan.re = new RegExp(whole[1], 'i')
      return plan
    } catch {
      /* 正则写错了就当普通词处理，下面继续拆 */
    }
  }

  const groups = raw.split('&')
  for (const g of groups) {
    const terms: QTerm[] = []
    for (const piece of splitTerms(g)) {
      // 一个词里可能还夹着 | 或逗号顿号
      for (const t of piece.split(/[|,，、]+/)) {
        const v = t.trim()
        if (!v) continue
        if (v.startsWith('!') && v.length > 1) {
          plan.nots.push(termToTest({ text: v.slice(1), wild: /[*?]/.test(v) }))
          continue
        }
        terms.push({ text: v, wild: /[*?]/.test(v) })
        if (groups.length === 1) plan.simple.push(v)
      }
    }
    if (terms.length) plan.groups.push(terms)
  }
  return plan
})

/** 多词时，哪些词一个都没命中（好让用户知道是搜不到还是压根没这个人） */
const missedTerms = computed(() => {
  const { simple, nots, groups } = searchPlan.value
  if (nots.length || groups.length !== 1 || simple.length < 2) return [] as string[]
  return simple.filter((t) => {
    const test = termToTest({ text: t, wild: /[*?]/.test(t) })
    return !persons.value.some((p) => test(haystack(p)))
  })
})

function haystack(p: Person): string {
  return `${p.name}\u0001${p.idCard}\u0001${p.types.join('、')}`.toLowerCase()
}

const filtered = computed(() => {
  let list = persons.value
  const plan = searchPlan.value
  if (plan.re || plan.groups.length || plan.nots.length) {
    list = list.filter((p) => {
      const hay = haystack(p)
      if (plan.re && !plan.re.test(`${p.name} ${p.idCard}`)) return false
      if (plan.nots.some((t) => t(hay))) return false
      return plan.groups.every((g) => g.some((t) => termToTest(t)(hay)))
    })
  }
  if (filter.value === 'missing') list = list.filter((p) => p.missing.length > 0)
  if (filter.value === 'issue') list = list.filter((p) => p.issues.length > 0)
  // 证件多选：勾几个就得同时有这几个（AND），可和上面的快捷筛选叠加
  if (certPicks.value.length) {
    list = list.filter((p) => certPicks.value.every((t) => hasCertType(p, t)))
  }


  const arr = [...list]
  if (sortKey.value === 'name') arr.sort(byName)
  else if (sortKey.value === 'certs') arr.sort((a, b) => b.certs.length - a.certs.length)
  else arr.sort((a, b) => b.updated - a.updated)

  // 搜了多个「或」词（张三 | 李四 / 张三 李四）：结果按你输入的顺序分段排，
  // 先 张三 那一组、再 李四 那一组；同一组里保持上面选的排序（sort 是稳定的）
  if (!plan.re && plan.groups.some((g) => g.length > 1)) {
    const tests = plan.groups.map((g) => g.map((t) => termToTest(t)))
    const rank = new Map<string, number[]>()
    for (const p of arr) {
      const hay = haystack(p)
      rank.set(
        p.dirName,
        tests.map((ts) => {
          const i = ts.findIndex((t) => t(hay))
          return i < 0 ? 9999 : i
        })
      )
    }
    arr.sort((a, b) => {
      const ra = rank.get(a.dirName) ?? []
      const rb = rank.get(b.dirName) ?? []
      for (let i = 0; i < Math.max(ra.length, rb.length); i++) {
        if (ra[i] !== rb[i]) return (ra[i] ?? 0) - (rb[i] ?? 0)
      }
      return 0
    })
  }
  return arr
})

const current = computed(() => persons.value.find((p) => p.dirName === selectedDir.value) ?? null)

// 小窗开着时，主界面选谁它就显示谁
watch(current, (p) => {
  if (miniOn.value) void miniSetPerson(p?.name ?? '').catch(() => {})
})

/** 复制当前筛选出来的名单：一行一个文件夹名（姓名+身份证号），跟目录名一模一样 */
async function copyList() {
  const rows = filtered.value.map((p) => p.dirName)
  if (!rows.length) {
    toast('没有可复制的名单', 'bad')
    return
  }
  const ok = await copyText(rows.join('\n'))
  toast(ok ? `已复制 ${rows.length} 人` : '复制失败，试试选中后 Ctrl+C', ok ? 'ok' : 'bad')
}

async function toggleMini(on: boolean) {
  miniOn.value = on
  try {
    if (on) {
      await miniSetPerson(current.value?.name ?? '')
      await miniOpen()
    } else {
      await miniHide()
    }
  } catch (e) {
    toast(errText(e), 'bad')
    miniOn.value = false
  }
}

/* ------------------------------- 基础 ------------------------------- */

/** 设置改在这边（侧栏开关）时，通知设置窗口跟着变，别两边显示不一样 */
async function emitSettings(payload: Record<string, unknown>) {
  if (!isTauri()) return
  const { emit } = await import('@tauri-apps/api/event')
  await emit('settings-changed', payload).catch(() => {})
}

function setMask(v: boolean) {
  maskId.value = v
  void persist()
  void emitSettings({ maskId: v })
}

function openSettings(group?: string) {
  void openSettingsWindow(group).catch((e) => toast(errText(e), 'bad'))
}

function toast(text: string, kind: ToastItem['kind'] = 'info') {
  const id = ++toastId
  toasts.value = [...toasts.value, { id, text, kind }]
  window.setTimeout(() => {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }, 3200)
}

async function withBusy<T>(fn: () => Promise<T>, okMsg?: string): Promise<T | null> {
  try {
    const r = await fn()
    if (okMsg) toast(okMsg, 'ok')
    return r
  } catch (e) {
    toast(errText(e), 'bad')
    return null
  }
}

/** 启用/关闭快捷键绑定：存设置并立刻重注册全局热键 */
async function setHotkeyBind(on: boolean) {
  await patchSettings({ hotkeyBind: on })
  try {
    const failed = await hotkeysApply()
    toast(
      on ? (failed.length ? `有的键没注册上：${failed.join('；')}` : '快捷键已启用') : '快捷键已关闭',
      failed.length ? 'bad' : 'ok'
    )
  } catch (e) {
    toast(errText(e), 'bad')
  }
}

/**
 * 证件处理面板里改「生成后套标题样式」的两个键（姓名标题 / 证件名标题）。
 * 这两个只在那里面改；「插入姓名」是全局热键，还在设置窗口的「快捷键与小窗」里。
 */
async function setCardgenHotkey(field: 'titleKeyName' | 'titleKeyCert', combo: string) {
  const patch: Partial<Settings> = {}
  if (field === 'titleKeyName') patch.titleKeyName = combo
  else patch.titleKeyCert = combo
  await patchSettings(patch)
}

/** 证件汇编存到哪：空 = 程序自己的 data/export */
async function setExportDir(p: string) {
  // 只补丁这一个字段；persist() 会从磁盘重读整份配置，刚改的 exportDir 会被旧值盖掉
  await patchSettings({ exportDir: p })
}

/**
 * 配置写入排队：「读盘 → 合并 → 写盘」必须串行。
 * 两个操作挨着点（比如拖窗口存一次、紧接着改快捷键）时，如果并发跑，
 * 后一个会读到前一个还没写进去的旧盘，把自己刚改的字段连同旧的整份写回去。
 */
let settingsChain: Promise<void> = Promise.resolve()
function queueSettings(job: () => Promise<void>): Promise<void> {
  const run = settingsChain.then(job)
  settingsChain = run.catch(() => {})
  return run
}

/**
 * 只改一个字段：先把内存里的值改掉（界面立刻跟着变），再排队「读盘 → 合并 → 写盘」。
 *
 * 界面不等存盘：存盘要读写文件、还要同步托盘/开机启动/热键，万一某一次卡住，
 * 后面排队的写入会一起堵死，界面就变成「点了没反应」。内存先改，
 * 就算写盘慢或失败，用户看到的也已经是新状态（失败会弹提示）。
 */
async function patchSettings(patch: Partial<Settings>) {
  settings.value = { ...settings.value, ...patch }
  await queueSettings(async () => {
    const disk = await loadSettings().catch(() => settings.value)
    const next: Settings = { ...disk, ...patch }
    settings.value = next
    try {
      await saveSettings(next)
    } catch (e) {
      toast(`配置没能保存：${errText(e)}`, 'bad')
    }
  })
}

async function persist() {
  await queueSettings(async () => {
    // 先读盘再合并：设置窗口可能刚改过默认证件类型、快捷键、路径这些，
    // 主窗手里的副本是旧的，直接整份写回去会把它们盖掉（这就是"保存完再打开就没了"）
    const disk = await loadSettings().catch(() => settings.value)
    const next: Settings = { ...disk, rootDir: root.value, maskId: maskId.value }
    settings.value = next
    try {
      await saveSettings(next)
    } catch (e) {
      toast(`配置没能保存：${errText(e)}`, 'bad')
    }
  })
}

/** 扫描序号：连续切目录 / 刷新时只认最后一次的结果，旧请求晚回来不会盖掉新名单 */
let reloadSeq = 0

async function reload() {
  if (!root.value) return
  const seq = ++reloadSeq
  loading.value = true
  scanError.value = ''
  const t = window.setTimeout(() => {
    if (seq === reloadSeq) slowLoading.value = true
  }, 300)
  try {
    const r = await scanRoot(root.value)
    if (seq !== reloadSeq) return
    report.value = r
    if (selectedDir.value && !r.persons.some((p) => p.dirName === selectedDir.value)) {
      selectedDir.value = ''
    }
  } catch (e) {
    if (seq !== reloadSeq) return
    report.value = null
    scanError.value = errText(e)
  } finally {
    window.clearTimeout(t)
    if (seq === reloadSeq) {
      loading.value = false
      slowLoading.value = false
    }
  }
}

async function pickRoot(path: string) {
  root.value = path
  selectedDir.value = ''
  search.value = ''
  filter.value = 'all'
  certPicks.value = []
  await persist()
  await reload()
}

/* ------------------------------- 人员 ------------------------------- */

function openCreate() {
  if (!root.value) {
    toast('先选名单目录', 'bad')
    return
  }
  void openPersonDialog('create', null)
}

function openEdit(p: Person) {
  void openPersonDialog('edit', p)
}

/** 新增/编辑都走这个独立小窗，返回值就是表单里的姓名 + 身份证号 */
async function openPersonDialog(mode: 'create' | 'edit', person: Person | null) {
  const v = await openDialog<{ name: string; idCard: string }>('person', { mode, person })
  if (!v?.name) return
  await submitPerson(mode, person, v)
}

async function submitPerson(
  mode: 'create' | 'edit',
  target: Person | null,
  v: { name: string; idCard: string }
) {
  if (mode === 'create') {
    const dir = await withBusy(() => createPerson(root.value, v.name, v.idCard), '已新增人员')
    if (dir) {
      await reload()
      selectedDir.value = dir
    }
    return
  }
  if (!target) return
  const r = await withBusy(
    () => updatePerson(root.value, target.dirName, v.name, v.idCard),
    '已保存'
  )
  if (r) {
    await reload()
    selectedDir.value = r.newDirName
    if (r.failed.length) {
      toast(`有 ${r.failed.length} 个证件没改名成功，去「命名异常」看一眼`, 'bad')
    }
  }
}

/** 确认框也走独立窗口：点了确定才执行 onOk */
async function ask(
  title: string,
  lines: string[],
  confirmText: string,
  danger: boolean,
  onOk: () => void | Promise<void>
) {
  const r = await openDialog<{ ok?: boolean }>('confirm', { title, lines, confirmText, danger })
  if (r?.ok) await onOk()
}

function askDeletePerson(p: Person) {
  void ask(
    '删除人员',
    [
      `确定删除「${p.name}」？`,
      `该人员文件夹下有 ${p.certs.length} 个证件，会一并移入系统回收站。`,
      '不是永久删除，回收站里可以还原。',
    ],
    '删除',
    true,
    async () => {
      const ok = await withBusy(() => deletePerson(root.value, p.dirName), '已移入回收站')
      if (ok !== null) {
        if (selectedDir.value === p.dirName) selectedDir.value = ''
        await reload()
      }
    }
  )
}

/* ------------------------------- 证件 ------------------------------- */

async function openCertDialog(mode: 'add' | 'rename' | 'replace', p: Person, c: Cert | null) {
  const v = await openDialog<{ certType: string; srcPath: string }>('cert', {
    mode,
    person: p,
    cert: c,
  })
  if (!v) return
  await submitCert(mode, p, c, v)
}

function openAddCert(p: Person) {
  void openCertDialog('add', p, null)
}

function openRenameCert(c: Cert) {
  if (!current.value) return
  void openCertDialog('rename', current.value, c)
}

function openReplaceCert(c: Cert) {
  if (!current.value) return
  void openCertDialog('replace', current.value, c)
}

async function submitCert(
  mode: 'add' | 'rename' | 'replace',
  p: Person,
  c: Cert | null,
  v: { certType: string; srcPath: string }
) {
  if (mode === 'add') {
    const ok = await withBusy(() => addCert(root.value, p.dirName, v.certType, v.srcPath), '已添加证件')
    if (ok) await reload()
  } else if (mode === 'rename' && c) {
    const ok = await withBusy(
      () => renameCert(root.value, p.dirName, c.fileName, v.certType),
      '已改名'
    )
    if (ok) await reload()
  } else if (mode === 'replace' && c) {
    const ok = await withBusy(
      () => replaceCert(root.value, p.dirName, c.fileName, v.srcPath),
      '已换图，旧图在回收站'
    )
    if (ok) await reload()
  }
}

function askDeleteCert(c: Cert) {
  const p = current.value
  if (!p) return
  void ask(
    '删除证件',
    [
      `确定删除「${c.certType}」？`,
      `文件：${c.fileName}`,
      '会移入系统回收站，可从回收站还原。',
    ],
    '删除',
    true,
    async () => {
      const ok = await withBusy(() => deleteCert(root.value, p.dirName, c.fileName), '已移入回收站')
      if (ok !== null) await reload()
    }
  )
}

/** 看大图：独立窗口，可拖到桌面任何地方 */
function openPreview(c: Cert) {
  void openDialog('preview', { cert: c })
}

/* 共享页只读详情看大图：网页端开不了桌面弹窗（dlg_open 不在白名单），走页面内浮层 */
const shareBig = ref<{ path: string; name: string } | null>(null)
const shareBigSrc = ref('')
const shareBigLoading = ref(false)
/** 大图请求序号：连点 / 关掉再开时只认最后一次的结果 */
let shareBigSeq = 0

async function openSharePreview(c: Cert) {
  const seq = ++shareBigSeq
  shareBig.value = { path: c.path, name: c.certType || c.fileName }
  shareBigSrc.value = ''
  shareBigLoading.value = true
  try {
    const d = await readImage(c.path, 1800)
    if (seq === shareBigSeq) shareBigSrc.value = d.dataUrl
  } catch {
    /* 读不到就留提示 */
  } finally {
    if (seq === shareBigSeq) shareBigLoading.value = false
  }
}

function closeSharePreview() {
  shareBigSeq++
  shareBig.value = null
  shareBigSrc.value = ''
  shareBigLoading.value = false
}

/* ------------------------------- 工具 ------------------------------- */

async function doNormalize() {
  if (!root.value) return
  const items = await withBusy(() => planNormalize(root.value))
  if (!items) return
  if (!items.length) {
    toast('命名都规范，没有要改的', 'ok')
    return
  }
  const r = await openDialog<{ items: RenamePlanItem[] }>('plan', { items })
  if (r?.items?.length) await applyPlan(r.items)
}

async function applyPlan(items: RenamePlanItem[]) {
  const r = await withBusy(() => applyNormalize(root.value, items))
  if (r) {
    toast(`已改名 ${r.done} 项`, 'ok')
    if (r.failed.length) toast(`${r.failed.length} 项没改成（多半是重名）`, 'bad')
    await reload()
  }
}

async function doImport() {
  if (!root.value) {
    toast('先选名单目录', 'bad')
    return
  }
  let path = ''
  if (!isTauri()) {
    path = 'D:\\示例数据\\名单.xlsx'
  } else {
    const r = await open({
      multiple: false,
      directory: false,
      filters: [{ name: '表格', extensions: ['xlsx', 'xls', 'xlsm'] }],
    })
    if (typeof r !== 'string') return
    path = r
  }
  const rows = await withBusy(() => parseExcel(path))
  if (!rows) return
  if (!rows.length) {
    toast('表格里没读到数据', 'bad')
    return
  }
  const r = await openDialog<{ rows: ExcelRow[] }>('import', { rows })
  if (r?.rows?.length) await createFromExcel(r.rows)
}

/** 导出一份 Excel 模板：用户照着表头填，不用猜 */
async function doSaveTemplate() {
  let path = ''
  if (!isTauri()) {
    path = 'D:////示例数据////名单模板.xlsx'
  } else {
    const r = await save({
      defaultPath: '名单模板.xlsx',
      filters: [{ name: 'Excel 表格', extensions: ['xlsx'] }],
    })
    if (typeof r !== 'string') return
    path = r
  }
  await withBusy(() => exportPersonTemplate(path), '模板已导出')
}

async function createFromExcel(rows: ExcelRow[]) {
  const r = await withBusy(() => batchCreate(root.value, rows, false))
  if (r) {
    toast(`已建 ${r.created.length} 个，跳过已存在 ${r.skipped.length} 个`, 'ok')
    if (r.failed.length) toast(`${r.failed.length} 个失败`, 'bad')
    await reload()
  }
}

/* ------------------------------- 窗口 ------------------------------- */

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
    await (win as unknown as {
      startResizeDragging: (dir: string) => Promise<void>
    }).startResizeDragging(RESIZE_MAP[d])
  } catch {
    /* 权限或平台不支持时静默 */
  }
}

async function onClose() {
  try {
    const st = isTauri() ? await currentWindowState() : null
    // 先读一遍磁盘上的配置：配色/打码可能在设置窗口里改过，别拿内存里的旧值盖掉
    const disk = await loadSettings().catch(() => settings.value)
    await saveSettings({ ...disk, rootDir: root.value, maskId: maskId.value, window: st, lastView: viewKey.value })
  } catch {
    /* 存不上也让用户关掉 */
  }
  void win?.close()
}

function onKey(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
    e.preventDefault()
    searchEl.value?.focus()
  }
}

let unlisten: (() => void) | undefined
let unDensity: (() => void) | undefined
/** 事件监听的解绑把手（mini / 设置变更） */
const unEvents: Array<() => void> = []

onMounted(async () => {
  if (shareMode) {
    shareMq = window.matchMedia('(min-width: 960px)')
    onShareMq()
    shareMq.addEventListener('change', onShareMq)
  }
  applyDensity()
  unDensity = watchDensity(() => applyDensity())
  window.addEventListener('keydown', onKey)

  // 兜底：万一配置读取得慢，1.5s 后强制把窗口显出来，不许一直看不见
  const showTimer = window.setTimeout(() => {
    void win?.show().catch(() => {})
  }, 1500)

  try {
    const s = await loadSettings()
    settings.value = s
    root.value = s.rootDir
    maskId.value = s.maskId
    themeKey.value = applyTheme(s.theme)

    if (isTauri()) {
      try {
        if (s.window) await restoreWindow(s.window)
        else await fitWindowToScreen()
      } catch {
        await fitWindowToScreen().catch(() => {})
      }
      maximized.value = (await win?.isMaximized().catch(() => false)) ?? false
      // 拖边缩放时 onResized 每帧都来，别每帧都 IPC 问一次（会拖慢拖动的手感）。
      // 停顿 120ms 才认为「这次缩放结束了」，再去问是不是最大化状态。
      let resizeTimer = 0
      // 系统级最小化（任务栏 / Win+D）不走标题栏按钮：靠这里发现「刚被最小化」补清一次
      let wasMin = false
      unlisten = await win?.onResized(() => {
        window.clearTimeout(resizeTimer)
        resizeTimer = window.setTimeout(async () => {
          maximized.value = (await win?.isMaximized().catch(() => false)) ?? false
          const min = (await win?.isMinimized().catch(() => false)) ?? false
          if (min && !wasMin) resetListView()
          wasMin = min
        }, 120)
      })
    }

    // 浏览器里看界面用（dev 专用，打包后这段会被摇掉）
    // ?demo=empty 空状态 / ?demo=list 列表 / ?demo=detail 带右侧详情
    const devQ =
      import.meta.env.DEV && !isTauri() ? new URLSearchParams(location.search) : null
    const demo = devQ?.get('demo') ?? null

    if (demo === 'empty') {
      root.value = ''
      report.value = null
    } else if (demo === 'list' || demo === 'detail') {
      root.value = 'D:\\示例数据\\名单'
      await reload()
      if (demo === 'detail') selectedDir.value = report.value?.persons[2]?.dirName ?? ''
    } else if (root.value) {
      await reload()
    }

    // 启动界面：设置里选了哪个就进哪个（局域网共享页固定证件处理；dev 预览不动）
    if (!shareMode && !demo) {
      openStartView(s)
      lastSavedView = viewKey.value
    }

    info.value = await appInfo().catch(() => info.value)

  if (isTauri()) {
    const { listen } = await import('@tauri-apps/api/event')
    // 这几个监听活到窗口销毁为止；留个把手，卸载时一起摘掉（不然热更新/重载会叠加监听）
    unEvents.push(
      await listen('mini-closed', () => {
        miniOn.value = false
      })
    )
    unEvents.push(
      await listen('mini-opened', () => {
        miniOn.value = true
      })
    )
    // 主窗被收起（常驻后台入托盘）/ 从托盘或热键唤回来：都清一次列表筛选，
    // 保证再看到的是完整名单（和重启程序后的表现一致）
    unEvents.push(await listen('main-hidden', () => resetListView()))
    unEvents.push(await listen('main-shown', () => resetListView()))
    // 设置窗口里改了配色 / 打码：主界面立刻跟上
    unEvents.push(await listen<{
      theme?: string
      maskId?: boolean
      sideMissing?: boolean
      sideIssue?: boolean
      sideCertTypes?: string[]
      statItems?: string[]
      rootDir?: string
      intakeDest?: string
      exportDir?: string
      /** 设置 › 应用管理改过导航结构（顺序 / 隐藏 / 分组 / 背景），要整份重读 */
      apps?: boolean
    }>('settings-changed', (e) => {
      const t = e.payload?.theme
      if (t && t !== themeKey.value) {
        themeKey.value = applyTheme(t)
        settings.value = { ...settings.value, theme: t }
      }
      // 应用管理改了导航：整份重读，导航立刻重排
      if (e.payload?.apps) {
        void loadSettings()
          .then((s) => {
            settings.value = s
            // 当前模块被隐藏了 → 退回人员名单，别停在看不见的界面上
            if (navHidden.value.includes(viewKey.value)) goView('list')
          })
          .catch(() => {})
      }
      const m = e.payload?.maskId
      if (typeof m === 'boolean' && m !== maskId.value) {
        maskId.value = m
        void persist()
      }
      // 侧栏筛选项在设置里改过：主界面立刻重算，不用重开
      const p2 = e.payload ?? {}
      if (
        typeof p2.sideMissing === 'boolean' ||
        typeof p2.sideIssue === 'boolean' ||
        Array.isArray(p2.sideCertTypes) ||
        Array.isArray(p2.statItems)
      ) {
        settings.value = {
          ...settings.value,
          sideMissing: p2.sideMissing ?? settings.value.sideMissing,
          sideIssue: p2.sideIssue ?? settings.value.sideIssue,
          sideCertTypes: p2.sideCertTypes ?? settings.value.sideCertTypes,
          statItems: p2.statItems ?? settings.value.statItems,
        }
        // 当前筛选项被关掉了就退回「全部人员」，免得列表空空如也
        if (!sideFilters.value.some((f) => f.key === filter.value)) filter.value = 'all'
        // 设置里把某个证件从侧栏隐藏了：已勾的也摘掉，别留着看不见的筛选条件
        const keep = certPicks.value.filter((t) => sideCertTypes.value.includes(t))
        if (keep.length !== certPicks.value.length) certPicks.value = keep
      }
      // 设置里换了名单目录：重新读一遍
      if (p2.rootDir && p2.rootDir !== root.value) {
        root.value = p2.rootDir
        settings.value = { ...settings.value, rootDir: p2.rootDir }
        void reload()
      }
      // 材料归位目标目录 / 汇编导出目录：主界面手里的副本跟着变（Intake / CardGen 都从这儿取）
      if (typeof p2.intakeDest === 'string' || typeof p2.exportDir === 'string') {
        settings.value = {
          ...settings.value,
          intakeDest: typeof p2.intakeDest === 'string' ? p2.intakeDest : settings.value.intakeDest,
          exportDir: typeof p2.exportDir === 'string' ? p2.exportDir : settings.value.exportDir,
        }
      }
    })
    )
  }
    // 浏览器预览：?q=xxx 直接带上搜索词，方便验证多词 / 正则
    if (devQ?.get('q')) search.value = devQ.get('q') as string
    // ?view=模块id 直接切到某个模块（共享页有自己的页签，不走 viewKey）
    const devView = devQ?.get('view')
    // 共享页支持 ?tab=gen 直接看证件处理（默认停在人员名单）
    if (shareMode && devQ?.get('tab') === 'gen') shareView.value = 'gen'
    if (!shareMode && isModuleId(devView)) viewKey.value = devView
    const devTheme = devQ?.get('theme')
    if (devTheme) themeKey.value = applyTheme(devTheme)
  } catch (e) {
    toast(errText(e), 'bad')
  } finally {
    window.clearTimeout(showTimer)
    void win?.show().catch(() => {})
  }
})

onUnmounted(() => {
  shareMq?.removeEventListener('change', onShareMq)
  window.removeEventListener('keydown', onKey)
  unlisten?.()
  unDensity?.()
  for (const off of unEvents.splice(0)) off()
})
</script>

<template>
  <div class="app-shell" :data-maximized="maximized">
    <div
      v-for="d in RESIZE_DIRS"
      :key="d"
      class="edge-grab"
      :class="`edge-${d.toLowerCase()}`"
      @mousedown.prevent="startResize(d)"
    />

    <TitleBar
      v-if="!shareMode"
      title="证件管家"
      :subtitle="root || '未选择名单目录'"
      :maximized="maximized"
      @close="onClose"
      @minimize="resetListView"
    />

    <div class="main">
      <!-- 竖排「功能模块」导航：始终在最左边，面板只盖右边的内容区 -->
      <ModuleNav
        v-if="!shareMode"
        :active="viewKey"
        :order="navOrder"
        :groups="navGroups"
        :styles="navStyles"
        :hidden="navHidden"
        @select="goView"
        @open-settings="openSettings()"
      />

      <!-- 共享页（手机/别的电脑浏览器）：左侧竖排切换栏，和桌面版「功能模块」同一位置、同一套样式 -->
      <aside v-if="shareMode" class="share-nav">
        <div class="sn-title">功能模块</div>
        <div class="sn-group" role="tablist" aria-label="共享内容">
          <button
            type="button"
            role="tab"
            class="sn-btn"
            :aria-selected="shareView === 'list'"
            :class="{ on: shareView === 'list' }"
            title="人员名单：搜索、筛选、点人看证件"
            @click="shareView = 'list'"
          >
            人员名单
          </button>
          <button
            type="button"
            role="tab"
            class="sn-btn"
            :aria-selected="shareView === 'gen'"
            :class="{ on: shareView === 'gen' }"
            title="证件处理：勾选类型、生成 Word"
            @click="shareView = 'gen'"
          >
            证件处理
          </button>
        </div>
        <div class="sn-grow" />
        <p class="sn-note">只能看和生成<br />改设置请到电脑上</p>
      </aside>

      <div class="content">
      <!-- 共享页「人员名单」窄屏（手机）：只读卡片流；宽屏用桌面同款左筛选栏 + 表格 + 右侧详情 -->
      <ShareList
        v-if="shareMode && shareView === 'list' && !shareWide"
        :persons="filtered"
        :total="persons.length"
        :counts="counts"
        :filters="sideFilters"
        :filter="filter"
        :cert-filters="certFilters"
        :cert-picks="certPicks"
        :search="search"
        :mask-id="maskId"
        @update:search="search = $event"
        @update:filter="pickFilter"
        @toggle-cert="toggleCert"
        @clear-certs="certPicks = []"
      />

      <SideBar
        v-if="(!shareMode && !isToolView) || (shareMode && shareView === 'list' && shareWide)"
        :counts="counts"
        :stats="sideStats"
        :filters="sideFilters"
        :filter="filter"
        :cert-filters="certFilters"
        :cert-picks="certPicks"
        :mask-id="maskId"
        :version="info.version"
        :portable="info.portable"
        :data-root="info.dataRoot"
        @update:filter="pickFilter"
        @toggle-cert="toggleCert"
        @clear-certs="certPicks = []"
        @update:mask-id="setMask($event)"
        :mini-on="miniOn"
        @update:mini-on="toggleMini($event)"
        @open-data="openPath(info.dataRoot)"
        @open-settings="openSettings"
      />

      <section
        v-if="(!shareMode && !isToolView) || (shareMode && shareView === 'list' && shareWide)"
        class="stage"
      >
        <div class="toolbar">
          <div class="search">
            <Icon name="search" :size="14" class="sicon" />
            <input
              ref="searchEl"
              v-model="search"
              class="input"
              placeholder="搜索姓名 / 证件 / 身份证号（Ctrl+F）"
            />
            <button v-if="search" class="clear" title="清空" @click="search = ''">
              <Icon name="x" :size="12" />
            </button>
          </div>
          <div v-if="missedTerms.length" class="meta-line">
            <span class="miss-tip" :title="missedTerms.join('、')">
              {{ missedTerms.length }} 个名字没找到
            </span>
          </div>
          <button
            class="icon-btn"
            title="搜索语法：&#10;空格 / | / , → 或（王四 胡文明）&#10;&amp; → 且（保安员证 &amp; 缺）&#10;!词 → 排除（王 &amp; !李）&#10;* ? → 通配（张*）&#10;/正则/ → 正则（/^李/）&#10;&#10;都能搜：姓名、身份证号、证件清单"
          >
            <Icon name="info" :size="14" />
          </button>
          <button
            class="icon-btn"
            title="复制当前名单：一行一个文件夹名（姓名+身份证号）"
            :disabled="!filtered.length"
            @click="copyList"
          >
            <Icon name="copy" :size="14" />
          </button>
          <div class="grow" />
          <div v-if="!shareMode" class="tgroup">
            <button class="btn btn-sm btn-accent" :disabled="!root" @click="doNormalize">
              <Icon name="wand" :size="13" />规范命名
            </button>
            <button class="btn btn-sm btn-accent" :disabled="!root" @click="doImport">
              <Icon name="upload" :size="13" />导入 Excel
            </button>
            <button
              class="icon-btn"
              title="导出一份 Excel 模板（表头 + 怎么填），照着填再导入就不会认错列"
              @click="doSaveTemplate"
            >
              <Icon name="download" :size="14" />
            </button>
          </div>
          <button
            v-if="!shareMode"
            class="btn btn-sm btn-primary"
            :disabled="!root"
            @click="openCreate"
          >
            <Icon name="plus" :size="13" />新增人员
          </button>
        </div>

        <div class="table-area">
          <!-- 没选目录 -->
          <EmptyState
            v-if="!root"
            icon="folder"
            title="先选一个名单目录"
            :desc="
              shareMode
                ? '主机还没有设置名单目录，请在电脑上的「设置 › 文件与数据」里选择。'
                : '目录长这样：名单\\姓名+身份证号\\姓名+身份证号-证件类型.png。选好之后这里会列出所有人，缺哪张证件、名字哪里不规范都会标出来。'
            "
            :action="shareMode ? '' : '选择名单目录'"
            @action="pickRoot('D:\\示例数据\\名单')"
          />

          <!-- 读取中 -->
          <div v-else-if="loading || (slowLoading && !report)" class="loading">
            <span class="spin" />
            <span>正在读取名单…</span>
          </div>

          <!-- 出错 -->
          <EmptyState
            v-else-if="scanError"
            icon="alert"
            title="读不了这个目录"
            :desc="scanError"
            action="重试"
            @action="reload"
          />

          <!-- 空目录 -->
          <EmptyState
            v-else-if="report && persons.length === 0"
            icon="users"
            title="这个目录里没有人员文件夹"
            :desc="
              shareMode
                ? '主机名单目录里还没有人员文件夹。'
                : '人员文件夹的名字必须是「姓名+身份证号」。可以先新增一个人，或者用 Excel 批量建。'
            "
            :action="shareMode ? '' : '新增第一个人员'"
            @action="openCreate"
          />

          <!-- 筛选后为空 -->
          <EmptyState
            v-else-if="!filtered.length"
            icon="search"
            title="没有符合条件的人"
            :desc="search ? `「${search}」没匹配到任何人` : '换个筛选条件试试'"
            action="看全部人员"
            @action="filter = 'all'; search = ''; certPicks = []"
          />

          <PersonTable
            v-else
            :persons="filtered"
            :selected-dir="selectedDir"
            :mask-id="maskId"
            :sort-key="sortKey"
            :columns="shareMode ? shareCols : listCols"
            :readonly="shareMode"
            @select="selectedDir = $event"
            @edit="openEdit"
            @remove="askDeletePerson"
            @sort="sortKey = $event"
            @copied="(ok, name) => toast(ok ? `已复制：${name}` : '复制失败', ok ? 'ok' : 'bad')"
          />
        </div>
      </section>

      <CardGen
        v-if="shareMode ? shareView === 'gen' : viewKey === 'gen'"
        :root="root"
        :persons="persons"
        :selected="selectedDir"
        :export-path="settings.exportDir"
        :default-types="settings.defaultCertTypes ?? []"
        :hotkey-bind="settings.hotkeyBind ?? true"
        :title-key-name="settings.titleKeyName"
        :title-key-cert="settings.titleKeyCert"
        @hotkey-bind="setHotkeyBind"
        @hotkey-change="setCardgenHotkey"
        :standalone="shareMode"
        @close="shareMode ? undefined : goView('list')"
        @toast="toast"
        @export-change="setExportDir"
      />

      <Intake
        v-if="viewKey === 'sequence' || viewKey === 'reverse'"
        :root="root"
        :persons="persons"
        :selected="selectedDir"
        :initial-mode="viewKey === 'sequence' ? 'sequence' : 'reverse'"
        :dest="settings.intakeDest"
        :default-types="settings.defaultCertTypes ?? []"
        @close="goView('list')"
        @open-settings="openSettings"
        @toast="toast"
        @done="reload"
        @new-person="goView('list'); openCreate()"
      />

      <!-- 七个工具模块：各自独立，不依赖名单目录 -->
      <FileScanner v-if="viewKey === 'scan'" @toast="toast" />
      <FolderCreator v-if="viewKey === 'folder'" @toast="toast" />
      <OutlineReader v-if="viewKey === 'outline'" @toast="toast" />
      <SheetNames v-if="viewKey === 'sheets'" @toast="toast" />
      <ColumnCompare v-if="viewKey === 'compare'" />
      <ColumnSplit v-if="viewKey === 'split'" />
      <NewlineReplace v-if="viewKey === 'newline'" />

      <Transition name="slide">
        <PersonDetail
          v-if="current && viewKey === 'list' && (!shareMode || (shareView === 'list' && shareWide))"
          :person="current"
          :mask-id="maskId"
          :readonly="shareMode"
          @close="selectedDir = ''"
          @edit="openEdit"
          @remove="askDeletePerson"
          @open-folder="openPath($event.path)"
          @add-cert="openAddCert"
          @preview="shareMode ? openSharePreview($event) : openPreview($event)"
          @rename-cert="openRenameCert"
          @replace-cert="openReplaceCert"
          @delete-cert="askDeleteCert"
        />
      </Transition>
      </div>
    </div>

    <!-- 共享页只读详情里点证件看大图（网页端不能开桌面弹窗） -->
    <div v-if="shareBig" class="share-big" @click="closeSharePreview">
      <img v-if="shareBigSrc" :src="shareBigSrc" :alt="shareBig.name" @click.stop />
      <span v-else-if="shareBigLoading" class="sb-tip">正在读取大图…</span>
      <span v-else class="sb-tip">这张图暂时读不到</span>
      <div class="sb-cap">{{ shareBig.name }}</div>
    </div>

    <!-- 弹窗都在独立小窗里（设置、新增人员、确认、看大图…），主窗只留提示条 -->
    <Toast :items="toasts" />
    <!-- 工具模块的页面内提示 / 输入框 / 确认框（和两个工具小窗共用一套，见 lib/inline.ts） -->
    <InlineHost />
  </div>
</template>

<style scoped>
.app-shell {
  position: relative;
  height: 100vh;
  width: 100vw;
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-window);
  border: 1px solid var(--window-border);
  background: var(--window-layer);
  overflow: hidden;
}
.app-shell[data-maximized='true'] {
  border-radius: 0;
  border-color: transparent;
}

/* 共享页左侧竖排切换栏：和桌面版「功能模块」导航同一位置、同一套样式 */
.share-nav {
  flex: none;
  width: 148px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  background: var(--panel);
  border-right: 1px solid var(--border);
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
}
.sn-title {
  padding: 2px 8px 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
  white-space: nowrap;
}
.sn-group {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--accent) 8%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 14%, transparent);
}
.sn-btn {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  height: calc(var(--ctl-h) + 4px);
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font: inherit;
  font-size: var(--fs);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background 0.14s, color 0.14s;
}
.sn-btn:hover {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--text);
}
.sn-btn.on {
  background: color-mix(in srgb, var(--accent) 26%, transparent);
  color: var(--text);
  font-weight: 600;
}
.sn-btn.on:hover {
  background: color-mix(in srgb, var(--accent) 32%, transparent);
}
.sn-grow {
  flex: 1;
  min-height: 8px;
}
.sn-note {
  margin: 0;
  padding: 4px 8px 2px;
  font-size: var(--fs-xs, 11px);
  line-height: 1.5;
  color: var(--text-dim);
}
@media (max-width: 560px) {
  .share-nav {
    width: 104px;
    padding: 8px 6px;
    gap: 6px;
  }
  .sn-group {
    padding: 4px;
  }
  .sn-btn {
    height: calc(var(--ctl-h) + 2px);
    padding: 0 4px;
    font-size: 12px;
  }
  .sn-title,
  .sn-note {
    padding-left: 4px;
    padding-right: 4px;
  }
}

.main {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
}

/* 模块导航右边的整块内容区：面板（证件处理 / 照片分类 / 反向匹配）都是 absolute inset:0，
   挂在这一层上，所以只会盖住内容区，最左边的「功能模块」导航始终露着 */
.content {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
}

.stage {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  padding: 12px var(--pad) var(--pad);
  gap: 10px;
  background: var(--bg);
}

.toolbar {
  flex: none;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  min-width: 0;
}
.toolbar .btn {
  flex: none;
}
/* 一组按钮共享一个底，像分段控件，比一排同权重的按钮干净 */
.tgroup {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: calc(var(--radius-ctl) + 2px);
  background: color-mix(in srgb, var(--card) 45%, transparent);
}
.tgroup .btn {
  border-color: transparent;
  background: transparent;
  box-shadow: none;
}
.tgroup .btn:hover {
  background: var(--card-hi);
}
.search {
  position: relative;
  flex: 1 1 auto;
  min-width: 220px;
  max-width: 320px;
}
/* 窄窗口：搜索框独占整行并铺满，否则右边空一大块 */
@media (max-width: 1060px) {
  .search {
    flex: 1 1 100%;
    max-width: none;
  }
}
.search .input {
  padding-left: 30px;
  padding-right: 26px;
}
.sicon {
  position: absolute;
  left: 9px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--text-dim);
  pointer-events: none;
}
.clear {
  position: absolute;
  right: 6px;
  top: 50%;
  transform: translateY(-50%);
  border: 0;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
  display: grid;
  place-items: center;
  padding: 2px;
  border-radius: var(--radius-mini);
}
.clear:hover {
  color: var(--text);
  background: var(--card-hi);
}
.miss-tip {
  margin-left: 8px;
  color: var(--warn);
}
.meta-line {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
/* 窗口窄的时候先牺牲「筛选后条数」，保住三个主按钮 */
@media (max-width: 1240px) {
  .meta-line {
    display: none;
  }
}
/* 只在宽的时候把右边那组按钮顶到最右；窄的时候让位给折行，别硬占一行空间 */
.grow {
  flex: none;
  width: 0;
  margin-left: auto;
}

.table-area {
  flex: 1;
  min-height: 0;
  position: relative;
}

.loading {
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-sub);
  font-size: var(--fs-sm);
}
.spin {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  border: 2px solid var(--border-hi);
  border-top-color: var(--accent);
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.slide-enter-active,
.slide-leave-active {
  transition: transform 0.18s ease, opacity 0.18s ease;
}
.slide-enter-from,
.slide-leave-to {
  transform: translateX(10px);
  opacity: 0;
}

/* 贴边缩放手柄：边 6px 宽；四角 16×16，压在圆角上（8px 的话大半落在圆角外的透明区，抓不住） */
.edge-grab {
  position: absolute;
  z-index: 40;
}
.edge-n {
  top: 0;
  left: 12px;
  right: 12px;
  height: 6px;
  cursor: ns-resize;
}
.edge-s {
  bottom: 0;
  left: 12px;
  right: 12px;
  height: 6px;
  cursor: ns-resize;
}
.edge-w {
  left: 0;
  top: 12px;
  bottom: 12px;
  width: 6px;
  cursor: ew-resize;
}
.edge-e {
  right: 0;
  top: 12px;
  bottom: 12px;
  width: 6px;
  cursor: ew-resize;
}
.edge-nw {
  top: 0;
  left: 0;
  width: 16px;
  height: 16px;
  cursor: nwse-resize;
}
.edge-ne {
  top: 0;
  right: 0;
  width: 16px;
  height: 16px;
  cursor: nesw-resize;
}
.edge-sw {
  bottom: 0;
  left: 0;
  width: 16px;
  height: 16px;
  cursor: nesw-resize;
}
.edge-se {
  bottom: 0;
  right: 0;
  width: 16px;
  height: 16px;
  cursor: nwse-resize;
}
.app-shell[data-maximized='true'] .edge-grab {
  display: none;
}

/* 共享页只读详情的大图浮层 */
.share-big {
  position: fixed;
  inset: 0;
  z-index: 9999;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 18px;
  background: rgba(0, 0, 0, 0.86);
}
.share-big img {
  max-width: 100%;
  max-height: calc(100% - 36px);
  object-fit: contain;
  border-radius: 6px;
}
.share-big .sb-tip,
.share-big .sb-cap {
  color: #cfd3d8;
  font-size: 13px;
}
</style>
