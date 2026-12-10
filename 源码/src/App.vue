<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { open, save } from '@tauri-apps/plugin-dialog'

import TitleBar from './components/TitleBar.vue'
import SideBar from './components/SideBar.vue'
import PersonTable from './components/PersonTable.vue'
import PersonDetail from './components/PersonDetail.vue'
import CardGen from './components/CardGen.vue'
import Intake from './components/Intake.vue'
import EmptyState from './components/EmptyState.vue'
import Toast from './components/Toast.vue'
import Icon from './components/Icon.vue'

import { errText, isShareMode, isTauri } from './api/client'
import {
  appInfo,
  loadSettings,
  miniHide,
  miniOpen,
  miniSetPerson,
  openPath,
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
/** 局域网共享页：只给「证件处理」这一块，名单列表和工具栏都不要 */
const shareMode = isShareMode()
const sortKey = ref<'name' | 'certs' | 'updated'>('name')
const maskId = ref(true)
const maximized = ref(false)
const searchEl = ref<HTMLInputElement | null>(null)

const toasts = ref<ToastItem[]>([])
let toastId = 0

const genOpen = ref(false)
/** 照片分类 / 反向匹配共用同一个面板，用模式区分入口 */
const intakeMode = ref<'reverse' | 'sequence' | null>(null)
const miniOn = ref(false)
/** 当前配色（8.1）：色值在 theme.css，这里只存选了哪一套 */
const themeKey = ref<ThemeKey>(cachedTheme())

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
  // 勾一个证件 = 只看有这个证件的人；标签直接用证件名，不加「有」
  for (const t of sideCertTypes.value) {
    out.push({ key: `has:${t}`, label: t })
  }
  return out
})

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
  if (filter.value.startsWith('has:')) {
    const t = filter.value.slice(4)
    list = list.filter((p) => hasCertType(p, t))
  }


  const arr = [...list]
  if (sortKey.value === 'name') arr.sort(byName)
  else if (sortKey.value === 'certs') arr.sort((a, b) => b.certs.length - a.certs.length)
  else arr.sort((a, b) => b.updated - a.updated)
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

function openSettings() {
  void openSettingsWindow().catch((e) => toast(errText(e), 'bad'))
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

/** 照片分类/反向匹配的目标目录：空 = 名单目录 */
async function setIntakeDest(p: string) {
  settings.value = { ...settings.value, intakeDest: p }
  await persist()
}

/** 证件汇编存到哪：空 = 程序自己的 data/export */
async function setExportDir(p: string) {
  settings.value = { ...settings.value, exportDir: p }
  await persist()
}

/** 只改一个字段：读盘、合并、存盘、同步内存（不会把别的字段盖掉） */
async function patchSettings(patch: Partial<Settings>) {
  const disk = await loadSettings().catch(() => settings.value)
  const next: Settings = { ...disk, ...patch }
  settings.value = next
  try {
    await saveSettings(next)
  } catch (e) {
    toast(`配置没能保存：${errText(e)}`, 'bad')
  }
}

async function persist() {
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
}

async function reload() {
  if (!root.value) return
  loading.value = true
  scanError.value = ''
  const t = window.setTimeout(() => (slowLoading.value = true), 300)
  try {
    const r = await scanRoot(root.value)
    report.value = r
    if (selectedDir.value && !r.persons.some((p) => p.dirName === selectedDir.value)) {
      selectedDir.value = ''
    }
  } catch (e) {
    report.value = null
    scanError.value = errText(e)
  } finally {
    window.clearTimeout(t)
    loading.value = false
    slowLoading.value = false
  }
}

async function pickRoot(path: string) {
  root.value = path
  selectedDir.value = ''
  search.value = ''
  filter.value = 'all'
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
    await saveSettings({ ...disk, rootDir: root.value, maskId: maskId.value, window: st })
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

onMounted(async () => {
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
      unlisten = await win?.onResized(() => {
        window.clearTimeout(resizeTimer)
        resizeTimer = window.setTimeout(async () => {
          maximized.value = (await win?.isMaximized().catch(() => false)) ?? false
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
    info.value = await appInfo().catch(() => info.value)

  if (isTauri()) {
    const { listen } = await import('@tauri-apps/api/event')
    await listen('mini-closed', () => {
      miniOn.value = false
    })
    await listen('mini-opened', () => {
      miniOn.value = true
    })
    // 设置窗口里改了配色 / 打码：主界面立刻跟上
    await listen<{
      theme?: string
      maskId?: boolean
      sideMissing?: boolean
      sideIssue?: boolean
      sideCertTypes?: string[]
      statItems?: string[]
      rootDir?: string
    }>('settings-changed', (e) => {
      const t = e.payload?.theme
      if (t && t !== themeKey.value) {
        themeKey.value = applyTheme(t)
        settings.value = { ...settings.value, theme: t }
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
      }
      // 设置里换了名单目录：重新读一遍
      if (p2.rootDir && p2.rootDir !== root.value) {
        root.value = p2.rootDir
        settings.value = { ...settings.value, rootDir: p2.rootDir }
        void reload()
      }
    })
  }
    // 浏览器预览：?q=xxx 直接带上搜索词，方便验证多词 / 正则
    if (devQ?.get('q')) search.value = devQ.get('q') as string
    if (devQ?.get('gen') || shareMode) genOpen.value = true
    if (devQ?.get('intake')) intakeMode.value = devQ.get('mode') === 'sequence' ? 'sequence' : 'reverse'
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
  window.removeEventListener('keydown', onKey)
  unlisten?.()
  unDensity?.()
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
    />

    <div class="main">
      <SideBar
        v-if="!shareMode"
        :counts="counts"
        :stats="sideStats"
        :filters="sideFilters"
        :filter="filter"
        :mask-id="maskId"
        :version="info.version"
        :portable="info.portable"
        :data-root="info.dataRoot"
        @update:filter="filter = $event"
        @update:mask-id="setMask($event)"
        :mini-on="miniOn"
        @update:mini-on="toggleMini($event)"
        @open-data="openPath(info.dataRoot)"
        @open-settings="openSettings"
      />

      <section v-if="!shareMode" class="stage">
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
          <div class="tgroup">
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
          <div class="tgroup">
            <button class="btn btn-sm btn-accent" :disabled="!root" @click="intakeMode = 'sequence'">
              <Icon name="folder" :size="13" />照片分类
            </button>
            <button class="btn btn-sm btn-accent" :disabled="!root" @click="intakeMode = 'reverse'">
              <Icon name="swap" :size="13" />反向匹配
            </button>
            <button class="btn btn-sm btn-accent" :disabled="!root" @click="genOpen = true">
              <Icon name="file" :size="13" />证件处理
            </button>
          </div>
          <button class="btn btn-sm btn-primary" :disabled="!root" @click="openCreate">
            <Icon name="plus" :size="13" />新增人员
          </button>
        </div>

        <div class="table-area">
          <!-- 没选目录 -->
          <EmptyState
            v-if="!root"
            icon="folder"
            title="先选一个名单目录"
            desc="目录长这样：名单\姓名+身份证号\姓名+身份证号-证件类型.png。选好之后这里会列出所有人，缺哪张证件、名字哪里不规范都会标出来。"
            action="选择名单目录"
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
            desc="人员文件夹的名字必须是「姓名+身份证号」。可以先新增一个人，或者用 Excel 批量建。"
            action="新增第一个人员"
            @action="openCreate"
          />

          <!-- 筛选后为空 -->
          <EmptyState
            v-else-if="!filtered.length"
            icon="search"
            title="没有符合条件的人"
            :desc="search ? `「${search}」没匹配到任何人` : '换个筛选条件试试'"
            action="看全部人员"
            @action="filter = 'all'; search = ''"
          />

          <PersonTable
            v-else
            :persons="filtered"
            :selected-dir="selectedDir"
            :mask-id="maskId"
            :sort-key="sortKey"
            @select="selectedDir = $event"
            @edit="openEdit"
            @remove="askDeletePerson"
            @sort="sortKey = $event"
            @copied="(ok, name) => toast(ok ? `已复制：${name}` : '复制失败', ok ? 'ok' : 'bad')"
          />
        </div>
      </section>

      <CardGen
        v-if="genOpen"
        :root="root"
        :persons="filtered"
        :selected="selectedDir"
        :export-path="settings.exportDir"
        :default-types="settings.defaultCertTypes ?? []"
        :hotkey-bind="settings.hotkeyBind ?? true"
        @hotkey-bind="setHotkeyBind"
        :standalone="shareMode"
        @close="shareMode ? undefined : (genOpen = false)"
        @toast="toast"
        @export-change="setExportDir"
      />

      <Intake
        v-if="intakeMode"
        :root="root"
        :persons="filtered"
        :selected="selectedDir"
        :initial-mode="intakeMode ?? 'reverse'"
        :dest="settings.intakeDest"
        :default-types="settings.defaultCertTypes ?? []"
        @close="intakeMode = null"
        @dest-change="setIntakeDest"
        @toast="toast"
        @done="reload"
        @new-person="intakeMode = null; openCreate()"
      />

      <Transition name="slide">
        <PersonDetail
          v-if="current"
          :person="current"
          :mask-id="maskId"
          @close="selectedDir = ''"
          @edit="openEdit"
          @remove="askDeletePerson"
          @open-folder="openPath($event.path)"
          @add-cert="openAddCert"
          @preview="openPreview"
          @rename-cert="openRenameCert"
          @replace-cert="openReplaceCert"
          @delete-cert="askDeleteCert"
        />
      </Transition>
    </div>

    <!-- 弹窗都在独立小窗里（设置、新增人员、确认、看大图…），主窗只留提示条 -->
    <Toast :items="toasts" />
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

.main {
  position: relative;
  flex: 1;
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
</style>
