<script setup lang="ts">
/**
 * 设置窗口（独立小窗，左侧导航 + 右侧内容）。
 *
 * 为什么改成左右结构：设置项会一直加（配色、显示、小窗、数据、以后还有导出/快捷键/更新…），
 * 原来从上到下排一长条，加到七八项就要滚，找东西全靠记。左边一列分组，加多少都不挤。
 *
 * 改完即存：没有「保存」按钮，点完就落盘 + 通知主窗口立刻生效。
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { listen } from '@tauri-apps/api/event'
import WindowShell from './components/WindowShell.vue'
import Icon from './components/Icon.vue'
import PathPicker from './components/PathPicker.vue'
import { errText, isTauri } from './api/client'
import { cardgenBootstrap } from './api/cardgen'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { appInfo, checkPath, hotkeysApply, loadSettings, openPath, saveSettings } from './api/sys'
import { shareApply, shareGetStatus, type ShareStatus } from './api/sys'
import { miniHide, miniOpen } from './api/sys'
import { miniState, settingsHide } from './api/panes'
import { applyTheme, cachedTheme, THEMES, type ThemeKey } from './lib/theme'
import { copyText } from './lib/clipboard'
import { comboFromEvent, prettyCombo } from './lib/hotkey'
import {
  GROUP_STYLES,
  MAX_NAV_GROUPS,
  MODULES,
  isModuleId,
  nextUnusedGroupStyle,
  normalizeAppGroups,
  normalizeAppOrder,
  normalizeGroupStyles,
  type ModuleId,
} from './lib/modules'
import {
  DEFAULT_LIST_COLUMNS,
  DEFAULT_LIST_HIDDEN,
  LIST_COLUMNS,
  listColumnDef,
  normalizeListColumns,
  normalizeListHidden,
  type ListColumnId,
} from './lib/listColumns'
import type { Settings } from './types'

/**
 * 设置分组：两大段。
 *  - 通用：跟哪个模块都没关系（配色、启动、快捷键、共享、文件与数据、关于）
 *  - 功能模块：11 个模块各占一组，这个模块自己的设置放自己那页，路径类统一留在「文件与数据」
 */
type GroupKey =
  | 'look'
  | 'apps'
  | 'boot'
  | 'keys'
  | 'share'
  | 'files'
  | 'about'
  | `m-${ModuleId}`

const GENERAL_NAV: { key: GroupKey; label: string; icon: string; desc: string }[] = [
  { key: 'look', label: '外观', icon: 'palette', desc: '配色' },
  { key: 'apps', label: '应用管理', icon: 'switch', desc: '启动界面、功能模块、分组背景' },
  { key: 'boot', label: '启动', icon: 'play', desc: '后台与开机' },
  { key: 'keys', label: '快捷键与小窗', icon: 'eye', desc: '全局热键、小窗' },
  { key: 'share', label: '局域网共享', icon: 'external', desc: '手机浏览器访问' },
  { key: 'files', label: '文件与数据', icon: 'folder', desc: '目录与备份' },
  { key: 'about', label: '关于', icon: 'info', desc: '版本' },
]

/** 设置导航里每个模块用的小图标 */
const MODULE_ICONS: Record<ModuleId, string> = {
  gen: 'wand',
  sequence: 'image',
  list: 'users',
  reverse: 'swap',
  scan: 'search',
  folder: 'folder',
  outline: 'file',
  sheets: 'idcard',
  compare: 'switch',
  split: 'swap',
  newline: 'refresh',
}

/**
 * 设置里只列「有自己的长期设置」的模块：
 *   证件处理（对齐 / 默认证件类型）、人员名单（列表列 / 统计 / 筛选）、换行替换（小窗热键）。
 * 其余模块（照片分类、反向匹配、文件扫描、文件夹创建、大纲读取、表名读取、列对比、分列）
 * 的选项都在面板里当场选，没有要长期保存的东西，不进设置导航。
 */
const SETTING_MODULE_IDS: ModuleId[] = ['gen', 'list', 'newline']

const group = ref<GroupKey>('look')
const paneEl = ref<HTMLElement | null>(null)

/**
 * 设置搜索索引：一条 = 某一分组里的一节。
 * title 必须和各分组里的 <h2> 文字一致（跳过去靠文字找标题）；keys 是多加的同义词。
 */
const SET_INDEX: { group: GroupKey; title: string; keys: string }[] = [
  { group: 'look', title: '程序配色', keys: '配色 主题 颜色 换肤 深色 浅色 皮肤' },
  { group: 'apps', title: '启动默认界面', keys: '启动 默认界面 启动后打开 打开哪个界面 模块' },
  { group: 'apps', title: '功能模块', keys: '功能模块 模块 显示 隐藏 顺序 导航 侧栏 模块管理 证件处理 照片分类 人员名单 反向匹配 文件扫描 文件夹创建 大纲读取 表名读取 列对比 分列 换行替换' },
  { group: 'apps', title: '分组背景', keys: '分组背景 分组 背景 颜色 导航底色 分组色' },
  { group: 'boot', title: '后台与开机', keys: '后台 托盘 最小化 开机自启 自启动 开机启动 唤出主界面' },
  { group: 'keys', title: '全局热键', keys: '全局热键 快捷键 键位 插入姓名 开关小窗 唤出主界面' },
  { group: 'keys', title: '生成后套标题样式', keys: '标题样式 套样式 姓名标题 证件名标题 快捷键' },
  { group: 'keys', title: '录入小窗', keys: '录入小窗 小窗 右下角 悬浮窗' },
  { group: 'share', title: '局域网共享', keys: '局域网 共享 手机 平板 网页 端口 口令 访问' },
  { group: 'files', title: '文件与数据', keys: '文件与数据 名单目录 常用路径 证件汇编保存位置 导出目录 材料归位目标目录 数据目录 备份 目录' },
  { group: 'about', title: '关于', keys: '关于 版本 版本号' },
  // 功能模块
  { group: 'm-gen', title: '证件对齐', keys: '证件处理 对齐 靠左 居中 靠右 表格 文档' },
  { group: 'm-gen', title: '默认证件类型', keys: '默认类型 默认证件类型 证件类型 生成 汇编 word' },
  { group: 'm-gen', title: '生成后套标题样式', keys: '证件处理 标题样式 姓名标题 证件名标题 套样式' },
  { group: 'm-list', title: '列表列', keys: '列表列 表格 列 顺序 显示 隐藏 姓名 证件 身份证号 更新 操作 文件夹名' },
  { group: 'm-list', title: '身份证号打码', keys: '打码 身份证号 星号 隐藏号码 显示' },
  { group: 'm-list', title: '顶部统计', keys: '顶部统计 统计 人员 证件 异常 数字' },
  { group: 'm-list', title: '快捷筛选', keys: '缺身份证 命名异常 号码异常 快捷筛选' },
  { group: 'm-list', title: '筛选证件', keys: '筛选证件 按证件看 显示哪些证件 隐藏 勾选' },
  { group: 'm-newline', title: '呼出 / 收起小窗的快捷键', keys: '换行替换 小窗 快捷键 热键 换行符 单元格 excel' },
]

const ALL_GROUPS = computed(() => {
  const mods = normalizeAppOrder(appOrder.value)
    .filter((id) => SETTING_MODULE_IDS.includes(id))
    .map((id) => ({
      key: `m-${id}` as GroupKey,
      label: moduleLabel(id),
      icon: MODULE_ICONS[id] ?? 'file',
      desc: '',
    }))
  return [...GENERAL_NAV, ...mods]
})
const navModules = computed(() => ALL_GROUPS.value.slice(GENERAL_NAV.length))
/** 模块在侧栏导航里被隐藏了：设置导航里仍留着（还能配），只是压暗标一下 */
const navItemOff = (key: string) =>
  key.startsWith('m-') && appHidden.value.includes(key.slice(2))
const gLabel = (k: GroupKey) => ALL_GROUPS.value.find((g) => g.key === k)?.label ?? ''

const setQuery = ref('')
const setHits = computed(() => {
  const words = setQuery.value.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  return SET_INDEX.filter((o) => {
    const hay = `${gLabel(o.group)} ${o.title} ${o.keys}`.toLowerCase()
    return words.every((w) => hay.includes(w))
  })
})

/** 点搜索结果：切到那一分组 → 滚到那一节 → 标题闪一下 */
async function jumpSetting(o: { group: GroupKey; title: string }) {
  setQuery.value = ''
  group.value = o.group
  await nextTick()
  const pane = paneEl.value
  if (!pane) return
  const hit = [...pane.querySelectorAll('h2')].find((h) => (h.textContent ?? '').trim() === o.title)
  if (!hit) {
    pane.scrollTop = 0
    return
  }
  hit.classList.remove('flash')
  void (hit as HTMLElement).offsetWidth
  hit.classList.add('flash')
  hit.scrollIntoView({ block: 'start', behavior: 'smooth' })
  window.setTimeout(() => hit.classList.remove('flash'), 1600)
}
const theme = ref<ThemeKey>(cachedTheme())
const maskId = ref(true)
const miniOn = ref(false)
const settings = ref<Settings>({
  schemaVersion: 1,
  rootDir: '',
  maskId: true,
  theme: cachedTheme(),
  window: null,
})
const info = ref({ version: '', dataRoot: '', portable: true })
/** 生成分组：证件类型清单（来自 types.json）+ 默认证件类型 + 输出目录 */
const certTypes = ref<{ name: string }[]>([])
const defaultTypes = ref<string[]>([])
const exportDir = ref('')
const intakeDest = ref('')
/** 常用名单目录（最多 8 个） */
const rootRecent = ref<string[]>([])
const MAX_RECENT = 8
/** 快捷键：小写存储，展示时转成 Ctrl+Alt+N */
const hkInsert = ref('ctrl+alt+n')
const hkMini = ref('ctrl+alt+m')
const docAlign = ref('center')
/** 侧栏筛选项：全部人员固定，其余按这里配 */
const sideMissing = ref(true)
const sideIssue = ref(true)
const sideCertTypes = ref<string[]>(['保安员证'])
const sideTypeQuery = ref('')
/** 顶部统计显示哪几项 */
const statItems = ref<string[]>(['people', 'certs', 'issue'])
/** 启动后默认打开哪个模块 + 接着上次 */
const startView = ref<ModuleId>('list')
const rememberView = ref(false)

/* ---------------- 应用管理：模块顺序 / 隐藏 / 分组 / 分组背景 ---------------- */
const appOrder = ref<ModuleId[]>(normalizeAppOrder(null))
const appHidden = ref<string[]>([])
const groupStyles = ref<string[]>(normalizeGroupStyles(null))
const appGroups = ref<Record<string, number>>(normalizeAppGroups(null, 2))
/** 界面上改的是「草稿」，点「保存」才落盘（V1.0 的应用管理就是这个脾气：组内内容一起改） */
const draftStyles = ref<string[]>([])
const draftGroups = ref<Record<string, number>>({})
const draftOrder = ref<ModuleId[]>([])
const draftHidden = ref<string[]>([])
const appsDirty = ref(false)

/** 把草稿重置成磁盘上的值 */
function resetDraft() {
  draftStyles.value = [...groupStyles.value]
  draftGroups.value = { ...appGroups.value }
  draftOrder.value = [...appOrder.value]
  draftHidden.value = [...appHidden.value]
  appsDirty.value = false
}

function markDirty() {
  appsDirty.value = true
}

/** 上下移一个模块（组内先后） */
function moveModule(id: ModuleId, dir: -1 | 1) {
  const i = draftOrder.value.indexOf(id)
  const j = i + dir
  if (i < 0 || j < 0 || j >= draftOrder.value.length) return
  const next = [...draftOrder.value]
  ;[next[i], next[j]] = [next[j], next[i]]
  draftOrder.value = next
  markDirty()
}

function toggleHidden(id: string) {
  const next = new Set(draftHidden.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  draftHidden.value = [...next]
  markDirty()
}

function setGroup(id: string, g: number) {
  draftGroups.value = { ...draftGroups.value, [id]: g }
  markDirty()
}

function setStyle(g: number, styleId: string) {
  const next = [...draftStyles.value]
  next[g] = styleId
  draftStyles.value = next
  markDirty()
}

function addGroup() {
  if (draftStyles.value.length >= MAX_NAV_GROUPS) return
  draftStyles.value = [...draftStyles.value, nextUnusedGroupStyle(draftStyles.value)]
  markDirty()
}

function removeGroup(g: number) {
  if (draftStyles.value.length <= 1) return
  const next = draftStyles.value.filter((_, i) => i !== g)
  // 被删掉那一组的模块挪到第一组，别把模块弄丢
  const groups = { ...draftGroups.value }
  for (const id of Object.keys(groups)) {
    if (groups[id] === g) groups[id] = 0
    else if (groups[id] > g) groups[id] -= 1
  }
  draftStyles.value = next
  draftGroups.value = groups
  markDirty()
}

function moveGroup(g: number, dir: -1 | 1) {
  const j = g + dir
  if (j < 0 || j >= draftStyles.value.length) return
  const styles = [...draftStyles.value]
  ;[styles[g], styles[j]] = [styles[j], styles[g]]
  const groups = { ...draftGroups.value }
  for (const id of Object.keys(groups)) {
    if (groups[id] === g) groups[id] = j
    else if (groups[id] === j) groups[id] = g
  }
  draftStyles.value = styles
  draftGroups.value = groups
  markDirty()
}

async function saveApps() {
  groupStyles.value = [...draftStyles.value]
  appGroups.value = { ...draftGroups.value }
  appOrder.value = [...draftOrder.value]
  appHidden.value = [...draftHidden.value]
  appsDirty.value = false
  await persist()
  say('已保存，导航立刻生效')
}

function cancelApps() {
  resetDraft()
  say('已放弃改动')
}

/** 模块名（给「启动默认界面」和模块列表用） */
const moduleLabel = (id: string) => MODULES.find((m) => m.id === id)?.label ?? id
const moduleHint = (id: string) => MODULES.find((m) => m.id === id)?.hint ?? ''

/** 草稿里某一组有几个显示着的模块 */
function countIn(g: number) {
  return draftOrder.value.filter(
    (id) => !draftHidden.value.includes(id) && (draftGroups.value[id] ?? 0) === g
  ).length
}

/* ---------------- 人员名单：列表列（顺序 / 显示 / 隐藏） ---------------- */
const listColumns = ref<ListColumnId[]>(normalizeListColumns(null))
const listHidden = ref<ListColumnId[]>(normalizeListHidden(null))
const colLabel = (id: string) => listColumnDef(id)?.label ?? id
const colHint = (id: string) => listColumnDef(id)?.hint ?? ''
const colLocked = (id: string) => !!listColumnDef(id)?.locked

/** 上移 / 下移一列（和相邻列换位，隐藏的列也一起排） */
function moveListCol(id: ListColumnId, dir: -1 | 1) {
  const i = listColumns.value.indexOf(id)
  const j = i + dir
  if (i < 0 || j < 0 || j >= listColumns.value.length) return
  const next = [...listColumns.value]
  ;[next[i], next[j]] = [next[j], next[i]]
  listColumns.value = next
  void persist()
}

/** 显示 / 隐藏一列（姓名列锁死不能隐藏） */
function toggleListCol(id: ListColumnId) {
  if (colLocked(id)) return
  const next = new Set(listHidden.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  listHidden.value = [...next] as ListColumnId[]
  void persist()
}

/** 恢复默认列：顺序与隐藏都回初始值 */
function resetListCols() {
  listColumns.value = [...DEFAULT_LIST_COLUMNS]
  listHidden.value = [...DEFAULT_LIST_HIDDEN]
  void persist()
  say('列表列已恢复默认')
}

/** 后台与开机：关闭主窗缩到托盘 / 开机自启 / 唤出主界面的热键 */
const runInBackground = ref(false)
const autoStart = ref(false)
const hkMain = ref('')
/** 呼出 / 收起换行替换小窗的热键（空 = 不启用） */
const hkNewline = ref('')
/** 局域网共享：改完点「应用」才启停（要重启监听） */
const shareOn = ref(false)
const sharePort = ref(18765)
const sharePassword = ref('')
const shareAnonymous = ref(false)
const shareStatus = ref<ShareStatus>({ running: false, port: 18765, urls: [], allowAnonymous: false })
const shareBusy = ref(false)
const sharePortError = ref('')

async function reloadShare() {
  shareStatus.value = await shareGetStatus().catch(() => shareStatus.value)
  shareOn.value = shareStatus.value.running
  // 配置里存过非法端口（比如 80）就回落到默认值，别让输入框一开就是错的
  const p = shareStatus.value.port
  sharePort.value = p >= 1024 && p <= 65535 ? p : 18765
  shareAnonymous.value = shareStatus.value.allowAnonymous
}

/** 刚打开设置时会把磁盘上的值灌进来，那次不要触发重启 */
let shareReady = false
let shareTimer: number | undefined

async function applyShare() {
  const port = Number(sharePort.value)
  const portOk = Number.isFinite(port) && port >= 1024 && port <= 65535
  // 关共享不该被端口卡住：端口填错了也必须能停下来，否则开关关了服务还在跑
  sharePortError.value = portOk ? '' : '端口要 1024-65535'
  if (!portOk && shareOn.value) return
  // 停下来时端口不合法就沿用当前（或上次）的端口，别把 80 这种值存进配置
  const last = shareStatus.value.port
  const usePort = portOk ? port : last >= 1024 && last <= 65535 ? last : 18765
  shareBusy.value = true
  try {
    const st = await shareApply(shareOn.value, usePort, sharePassword.value, shareAnonymous.value)
    shareStatus.value = st
    say(st.running ? `已保存，正在共享（端口 ${st.port}）` : '已保存，共享已关闭')
  } catch (e) {
    say(errText(e))
  } finally {
    shareBusy.value = false
  }
}

/** 改一下就存：开关 / 端口 / 匿名，全都防抖 400ms 后自动应用 */
function scheduleShareApply() {
  if (!shareReady) return
  window.clearTimeout(shareTimer)
  shareTimer = window.setTimeout(() => void applyShare(), 400)
}

watch([shareOn, sharePort, shareAnonymous], scheduleShareApply)

/** 口令用「输完再存」：每敲一个字就重启监听会把你手机反复踢下线 */
function commitSharePassword() {
  if (!shareReady) return
  void applyShare()
}

function randomPassword() {
  const chars = 'abcdefghjkmnpqrstuvwxyz23456789'
  sharePassword.value = Array.from({ length: 6 }, () => chars[Math.floor(Math.random() * chars.length)]).join('')
}
const STAT_OPTIONS = [
  { key: 'people', label: '人员', desc: '名单里一共多少人' },
  { key: 'certs', label: '证件', desc: '所有证件图片加起来多少张' },
  { key: 'issue', label: '异常', desc: '命名或号码有问题的，点它能直接筛出来' },
]

function toggleStat(key: string) {
  const next = new Set(statItems.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  statItems.value = [...next]
  void persist()
}
/** 正在录哪一条 */
const recording = ref<'insert' | 'mini' | 'main' | 'newline' | null>(null)
const typeQuery = ref('')

const shownTypes = computed(() => {
  const q = typeQuery.value.trim().toLowerCase()
  if (!q) return certTypes.value
  return certTypes.value.filter((t) => t.name.toLowerCase().includes(q))
})

const sideTypesShown = computed(() => {
  const q = sideTypeQuery.value.trim().toLowerCase()
  if (!q) return certTypes.value
  return certTypes.value.filter((t) => t.name.toLowerCase().includes(q))
})

function toggleSideCert(name: string) {
  const next = new Set(sideCertTypes.value)
  if (next.has(name)) next.delete(name)
  else next.add(name)
  sideCertTypes.value = [...next]
  void persist()
}

/** 全选：当前搜到的证件都勾上（没搜就是全部）；已勾的保留 */
function selectAllSideCerts() {
  const next = new Set(sideCertTypes.value)
  for (const t of sideTypesShown.value) next.add(t.name)
  sideCertTypes.value = [...next]
  void persist()
}

function toggleDefaultType(name: string) {
  const next = new Set(defaultTypes.value)
  if (next.has(name)) next.delete(name)
  else next.add(name)
  defaultTypes.value = [...next]
  void persist()
}
const note = ref('')

function say(msg: string) {
  note.value = msg
  window.setTimeout(() => {
    if (note.value === msg) note.value = ''
  }, 3200)
}

/**
 * 配置写入排队：这个窗口里连着点两下（改配色 + 改开关）时，两次「读盘 → 合并 → 写盘」
 * 必须串行，否则后一次会读到前一次还没落盘的旧值，把前一次的改动盖掉。
 */
let saveChain: Promise<void> = Promise.resolve()
function queueSave(job: () => Promise<void>): Promise<void> {
  const run = saveChain.then(job)
  saveChain = run.catch(() => {})
  return run
}

/** 落盘 + 告诉主窗口：配色 / 打码变了，立刻跟着变 */
async function persist() {
  await queueSave(persistOnce)
}

async function persistOnce() {
  try {
    // 先读一遍磁盘：主窗可能刚换了名单目录，别拿这个窗口的旧值把它盖回去
    const disk = await loadSettings().catch(() => settings.value)
    const next = {
      ...disk,
      theme: theme.value,
      maskId: maskId.value,
      defaultCertTypes: defaultTypes.value,
      exportDir: exportDir.value,
      intakeDest: intakeDest.value,
      rootRecent: rootRecent.value,
      hotkeyInsert: hkInsert.value,
      hotkeyMini: hkMini.value,
      docAlign: docAlign.value,
      sideMissing: sideMissing.value,
      sideIssue: sideIssue.value,
      sideCertTypes: sideCertTypes.value,
      statItems: statItems.value,
      startView: startView.value,
      rememberView: rememberView.value,
      appOrder: appOrder.value,
      appHidden: appHidden.value,
      appGroups: appGroups.value,
      groupStyles: groupStyles.value,
      listColumns: listColumns.value,
      listHidden: listHidden.value,
      runInBackground: runInBackground.value,
      autoStart: autoStart.value,
      hotkeyMain: hkMain.value,
      hotkeyNewline: hkNewline.value,
    }
    settings.value = next
    await saveSettings(next)
    if (isTauri()) {
      const { emit } = await import('@tauri-apps/api/event')
      await emit('settings-changed', {
        theme: theme.value,
        maskId: maskId.value,
        sideMissing: sideMissing.value,
        sideIssue: sideIssue.value,
        sideCertTypes: sideCertTypes.value,
        statItems: statItems.value,
        // 材料和汇编的落点也带过去：主界面那边的副本跟着变，不用重开
        intakeDest: intakeDest.value,
        exportDir: exportDir.value,
        // 应用管理改了导航结构：主界面收到后重读一遍配置
        apps: true,
      })
    }
  } catch (e) {
    say(`没能保存：${errText(e)}`)
  }
}

/** 路径最后一段当名字（常用路径 chip 上显示「名单」「名单2」） */
function baseName(p: string) {
  const parts = p.split(/[\\/]/).filter(Boolean)
  return parts.length ? parts[parts.length - 1] : p
}

/** 往常用路径里加一条：已在原位不动；满了不加新的（返回有没有记上） */
function pushRecent(list: string[], p: string) {
  if (list.includes(p)) return { list, added: true }
  if (list.length >= MAX_RECENT) return { list, added: false }
  return { list: [...list, p], added: true }
}

/**
 * 切到某个名单目录（选目录 / 常用路径 chip / 拖进输入框都走这里）：
 * 立刻落盘 + 通知主界面重读，并把它记进常用路径。
 */
async function switchRoot(p: string) {
  const path = p.trim()
  if (!path) return
  // 芯片里的老路径可能早被删了：先说清楚，别切过去再让主界面报「读不了这个目录」
  const r = await checkPath(path).catch(() => null)
  if (!r || !r.exists) {
    say(`这个目录找不到了：${path}`)
    return
  }
  if (!r.isDir) {
    say('名单目录要选文件夹')
    return
  }
  await queueSave(async () => {
    try {
      const disk = await loadSettings().catch(() => settings.value)
      const cur = Array.isArray(disk.rootRecent) && disk.rootRecent.length ? disk.rootRecent : rootRecent.value
      const { list, added } = pushRecent(cur, path)
      rootRecent.value = list
      const saved = { ...disk, rootDir: path, rootRecent: list }
      settings.value = saved
      await saveSettings(saved)
      if (isTauri()) {
        const { emit } = await import('@tauri-apps/api/event')
        await emit('settings-changed', { rootDir: path })
      }
      if (!added) say(`名单目录已切换；常用路径最多记 ${MAX_RECENT} 个，先 × 掉一个才会记下这条`)
      else say('名单目录已切换')
    } catch (e) {
      say(`没能保存：${errText(e)}`)
    }
  })
}

/** 常用路径里 × 一下：只从列表拿掉，不动磁盘上的文件夹，当前目录也不跟着变 */
async function removeRecent(p: string) {
  await queueSave(async () => {
    try {
      const disk = await loadSettings().catch(() => settings.value)
      const cur = Array.isArray(disk.rootRecent) ? disk.rootRecent : rootRecent.value
      const list = cur.filter((x) => x !== p)
      rootRecent.value = list
      const saved = { ...disk, rootRecent: list }
      settings.value = saved
      await saveSettings(saved)
      say('已从常用路径移除，磁盘上的文件夹没动')
    } catch (e) {
      say(`没能保存：${errText(e)}`)
    }
  })
}

function pickTheme(k: ThemeKey) {
  theme.value = applyTheme(k)
  void persist()
}

function toggleMask(v: boolean) {
  maskId.value = v
  void persist()
}

async function toggleMini(v: boolean) {
  miniOn.value = v
  try {
    if (v) await miniOpen()
    else await miniHide()
  } catch (e) {
    say(errText(e))
    miniOn.value = !v
  }
}

/** 选证件汇编的输出目录，选完立刻落盘 */
async function pickExportDir() {
  if (!isTauri()) {
    exportDir.value = 'D:////示例数据////输出'
    void persist()
    return
  }
  const p = await openDialog({ multiple: false, directory: true })
  if (typeof p === 'string') {
    exportDir.value = p
    void persist()
  }
}


function startRec(which: 'insert' | 'mini' | 'main' | 'newline') {
  recording.value = which
}

/** 录键：按下什么就记什么（单键、组合键都行），Esc 取消
 *  （生成后套标题样式的两个键不走这里 —— 它们只在「证件处理」面板的「功能」区改） */
async function onRecordKey(e: KeyboardEvent) {
  if (!recording.value) return
  e.preventDefault()
  e.stopPropagation()
  if (e.key === 'Escape') {
    recording.value = null
    return
  }
  // 用物理键码记录，标点、方向键和小键盘也能交给后端正确注册
  const combo = comboFromEvent(e, true)
  if (!combo) return
  const which = recording.value
  recording.value = null
  if (which === 'insert') hkInsert.value = combo
  else if (which === 'mini') hkMini.value = combo
  else if (which === 'newline') hkNewline.value = combo
  else hkMain.value = combo
  await persist()
  try {
    const failed = await hotkeysApply()
    say(failed.length ? `有的键没注册上：${failed.join('；')}` : '快捷键已生效')
  } catch (err) {
    say(errText(err))
  }
}

/** 选材料归位目标目录 */
async function pickIntakeDest() {
  if (!isTauri()) {
    intakeDest.value = 'D:////示例数据'
    void persist()
    return
  }
  const p = await openDialog({ multiple: false, directory: true })
  if (typeof p === 'string') {
    intakeDest.value = p
    void persist()
  }
}

function close() {
  if (isTauri()) void settingsHide().catch(() => {})
  else window.close()
}

let unMini: (() => void) | undefined
let unMini2: (() => void) | undefined
let unSync: (() => void) | undefined
let unFocus: (() => void) | undefined

onMounted(async () => {
  // 证件类型清单：设置窗口不需要 root，传空串只取 types.json
  try {
    const b = await cardgenBootstrap('')
    certTypes.value = b.types
  } catch {
    /* 读不到就只显示输入框 */
  }
  // 浏览器预览用：?group=show 直接看某一组（exe 里地址栏没有参数，走默认「外观」）
  const g = new URLSearchParams(location.search).get('group')
  if (g && ALL_GROUPS.value.some((x) => x.key === g)) group.value = g as GroupKey
  try {
    const s = await loadSettings()
    settings.value = s
    rootRecent.value = Array.isArray(s.rootRecent) ? [...s.rootRecent] : []
    // 老配置还没记过常用路径：把当前名单目录当第一条，别让列表空着
    if (!rootRecent.value.length && s.rootDir) rootRecent.value = [s.rootDir]
    theme.value = applyTheme(s.theme)
    maskId.value = s.maskId
    defaultTypes.value = s.defaultCertTypes ?? []
    exportDir.value = s.exportDir ?? ''
    intakeDest.value = s.intakeDest ?? ''
    hkInsert.value = s.hotkeyInsert || 'ctrl+alt+n'
    hkMini.value = s.hotkeyMini || 'ctrl+alt+m'
    docAlign.value = s.docAlign || 'center'
    sideMissing.value = s.sideMissing ?? true
    sideIssue.value = s.sideIssue ?? true
    sideCertTypes.value = s.sideCertTypes ?? ['保安员证']
    statItems.value = s.statItems ?? ['people', 'certs', 'issue']
    const sv = s.startView
    startView.value = isModuleId(sv) ? sv : 'list'
    rememberView.value = s.rememberView ?? false
    appOrder.value = normalizeAppOrder(s.appOrder)
    appHidden.value = Array.isArray(s.appHidden) ? [...s.appHidden] : []
    groupStyles.value = normalizeGroupStyles(s.groupStyles)
    appGroups.value = normalizeAppGroups(s.appGroups, groupStyles.value.length)
    resetDraft()
    listColumns.value = normalizeListColumns(s.listColumns)
    listHidden.value = normalizeListHidden(s.listHidden)
    runInBackground.value = s.runInBackground ?? false
    autoStart.value = s.autoStart ?? false
    hkNewline.value = s.hotkeyNewline ?? ''
    hkMain.value = s.hotkeyMain ?? ''
    sharePassword.value = s.sharePassword ?? ''
    await reloadShare()
    shareReady = true
    if (isTauri()) miniOn.value = await miniState().catch(() => false)
    info.value = await appInfo().catch(() => info.value)
  } catch (e) {
    say(errText(e))
  }
  if (!isTauri()) return
  // 主界面开关小窗、改打码，这边跟着变（事件是全局的，两边都能收到）
  unMini = await listen('mini-opened', () => (miniOn.value = true))
  unMini2 = await listen('mini-closed', () => (miniOn.value = false))
  unSync = await listen<{ theme?: string; maskId?: boolean }>('settings-changed', (e) => {
    if (e.payload?.theme && e.payload.theme !== theme.value) {
      theme.value = applyTheme(e.payload.theme)
      settings.value = { ...settings.value, theme: e.payload.theme }
    }
    if (typeof e.payload?.maskId === 'boolean') maskId.value = e.payload.maskId
  })
  // 主界面点「去设置里改」时带着分组名来（null = 从托盘/侧栏打开，停在原分组）
  unFocus = await listen<string | null>('settings-focus', (e) => {
    const g = e.payload
    if (typeof g === 'string' && ALL_GROUPS.value.some((x) => x.key === g)) group.value = g as GroupKey
  })
})

onMounted(() => {
  window.addEventListener('keydown', onRecordKey, true)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onRecordKey, true)
  unMini?.()
  unMini2?.()
  unSync?.()
  unFocus?.()
})
</script>

<template>
  <WindowShell title="设置" resizable :pad="false" @close="close">
    <div class="wrap">
      <nav class="nav">
        <div class="nsearch">
          <Icon name="search" :size="13" />
          <input
            v-model="setQuery"
            placeholder="搜索设置"
            spellcheck="false"
            @keydown.esc.stop="setQuery = ''"
            @keydown.enter.prevent="setHits[0] && jumpSetting(setHits[0])"
          />
          <button v-if="setQuery" type="button" class="nclr" title="清空" @click="setQuery = ''">
            <Icon name="x" :size="11" />
          </button>
        </div>
        <template v-if="setQuery.trim()">
          <button
            v-for="o in setHits"
            :key="`${o.group}:${o.title}`"
            type="button"
            class="sres"
            @click="jumpSetting(o)"
          >
            <span class="srg">{{ gLabel(o.group) }}</span>
            <span class="srt">{{ o.title }}</span>
          </button>
          <p v-if="!setHits.length" class="tip">没有匹配的设置</p>
        </template>
        <template v-else>
          <p class="nsec">通用</p>
          <button
            v-for="g in GENERAL_NAV"
            :key="g.key"
            class="nitem"
            :class="{ on: group === g.key }"
            :title="g.desc"
            @click="group = g.key"
          >
            <span class="nic"><Icon :name="g.icon" :size="14" /></span>
            <span class="nl">{{ g.label }}</span>
          </button>
          <template v-if="navModules.length">
            <p class="nsec">功能模块</p>
            <button
              v-for="g in navModules"
              :key="g.key"
              class="nitem"
              :class="{ on: group === g.key, off: navItemOff(String(g.key)) }"
              @click="group = g.key"
            >
              <span class="nic"><Icon :name="g.icon" :size="14" /></span>
              <span class="nl">{{ g.label }}</span>
            </button>
          </template>
        </template>
      </nav>

      <section ref="paneEl" class="pane">
        <!-- 外观 -->
        <template v-if="group === 'look'">
          <h2 class="pt">程序配色</h2>
          <p class="pd">点一下立刻生效，下次启动沿用。</p>
          <div class="themes">
            <button
              v-for="t in THEMES"
              :key="t.key"
              type="button"
              class="tcard"
              :class="{ on: theme === t.key }"
              :data-theme="t.key"
              @click="pickTheme(t.key)"
            >
              <span class="sw">
                <i class="s1" />
                <i class="s2" />
                <i class="s3" />
                <i class="s4" />
              </span>
              <span class="tn">
                {{ t.name }}
                <Icon v-if="theme === t.key" name="check" :size="12" />
              </span>
              <span class="td">{{ t.desc }}</span>
            </button>
          </div>
        </template>

        <!-- 应用管理（照 V1.0）：启动默认界面 + 功能模块 + 分组背景 -->
        <template v-else-if="group === 'apps'">
          <h2 class="pt">启动默认界面</h2>
          <p class="pd">
            程序启动后默认打开这个模块。下拉里只列当前显示的模块；如果以后把选中的模块隐藏了，
            启动时会自动改用它下面第一个显示的模块。点「保存」后下次启动生效。
          </p>
          <div class="field">
            <label class="fl">默认打开</label>
            <select
              class="input sel"
              :value="startView"
              @change="startView = ($event.target as HTMLSelectElement).value as ModuleId; void persist()"
            >
              <option v-for="m in MODULES" :key="m.id" :value="m.id">{{ m.label }}</option>
            </select>
          </div>

          <label class="row mt">
            <span class="rt">
              接着上次关掉时的界面
              <em>开着就回到上次退出的那个模块；上面选的只在上次没记录时兜底</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: rememberView }"
              role="switch"
              :aria-checked="rememberView"
              @click="rememberView = !rememberView; void persist()"
            >
              <i />
            </button>
          </label>

          <h2 class="pt mt">功能模块</h2>
          <p class="pd">
            侧栏「功能模块」按分组显示。不想用的模块可以隐藏；上下箭头调的是<em>组内先后</em>。
          </p>
          <div class="mods">
            <div v-for="(id, i) in draftOrder" :key="id" class="mod">
              <span class="mn" :class="{ off: draftHidden.includes(id) }">
                {{ moduleLabel(id) }}
                <em>{{ moduleHint(id) }}</em>
              </span>
              <select
                class="input mini"
                :value="draftGroups[id] ?? 0"
                @change="setGroup(id, Number(($event.target as HTMLSelectElement).value))"
              >
                <option v-for="g in draftStyles.length" :key="g" :value="g - 1">
                  分组{{ ['', '一', '二', '三', '四', '五', '六'][g] }}
                </option>
              </select>
              <button
                class="icon-btn"
                :disabled="i === 0"
                title="上移"
                @click="moveModule(id, -1)"
              >
                <Icon name="chevron" :size="13" class="up" />
              </button>
              <button
                class="icon-btn"
                :disabled="i === draftOrder.length - 1"
                title="下移"
                @click="moveModule(id, 1)"
              >
                <Icon name="chevron" :size="13" class="down" />
              </button>
              <button
                class="icon-btn"
                :class="{ danger: draftHidden.includes(id) }"
                :title="draftHidden.includes(id) ? '显示出来' : '隐藏'"
                @click="toggleHidden(id)"
              >
                <Icon :name="draftHidden.includes(id) ? 'eye' : 'x'" :size="13" />
              </button>
            </div>
          </div>

          <h2 class="pt mt">分组背景</h2>
          <p class="pd">
            侧栏「功能模块」按分组显示分组背景，用来区分不同类别的模块；可以增减分组，给每组选一套背景组合，
            点「保存」后生效。
          </p>
          <div class="groups">
            <div v-for="(st, g) in draftStyles" :key="g" class="grow-row">
              <span class="gn">分组{{ ['', '一', '二', '三', '四', '五', '六'][g + 1] }} · {{ countIn(g) }} 个</span>
              <div class="styles">
                <button
                  v-for="s in GROUP_STYLES"
                  :key="s.id"
                  type="button"
                  class="sbtn"
                  :class="{ on: st === s.id }"
                  :style="s.hue ? { '--sw': s.hue } : undefined"
                  @click="setStyle(g, s.id)"
                >
                  <i class="sw" :class="{ none: !s.hue }" />
                  {{ s.label }}
                </button>
              </div>
              <div class="gacts">
                <button class="icon-btn" :disabled="g === 0" title="上移" @click="moveGroup(g, -1)">
                  <Icon name="chevron" :size="13" class="up" />
                </button>
                <button
                  class="icon-btn"
                  :disabled="g === draftStyles.length - 1"
                  title="下移"
                  @click="moveGroup(g, 1)"
                >
                  <Icon name="chevron" :size="13" class="down" />
                </button>
                <button
                  class="icon-btn"
                  :disabled="draftStyles.length <= 1"
                  title="删掉这一组（组里的模块会挪到第一组）"
                  @click="removeGroup(g)"
                >
                  <Icon name="trash" :size="13" />
                </button>
              </div>
            </div>
            <button
              class="btn btn-sm"
              :disabled="draftStyles.length >= MAX_NAV_GROUPS"
              @click="addGroup"
            >
              <Icon name="plus" :size="13" />增加分组
            </button>
            <p class="hint">
              最多 {{ MAX_NAV_GROUPS }} 组；侧栏固定按 分组一 → 分组二 → 分组三 排列，↑↓ 是把相邻两组的内容对调
              （模块和背景色一起走）；删掉分组时，组里的模块会挪到第一组。
            </p>
          </div>

          <div class="savebar">
            <button class="btn btn-primary" :disabled="!appsDirty" @click="saveApps">保存</button>
            <button class="btn" :disabled="!appsDirty" @click="cancelApps">取消</button>
            <span class="hint">{{ appsDirty ? '有改动没保存' : '没有改动' }}</span>
          </div>
        </template>

        <!-- 人员名单：列表列 + 打码 + 侧栏 -->
        <template v-else-if="group === 'm-list'">
          <h2 class="pt">人员名单</h2>
          <p class="pd">
            看名单、筛选、补证件。中间表格显示哪些列、左边侧栏显示什么，都在这一页配。改完立刻生效，不用重启。
          </p>

          <h2 class="pt mt">列表列</h2>
          <p class="pd">
            表格显示哪几列、按什么顺序排。眼睛按钮切换显示 / 隐藏；姓名列是行标识，固定显示、不能隐藏。
            上下箭头调的是列顺序，隐藏的列也一起排。
          </p>
          <div class="mods">
            <div
              v-for="(id, i) in listColumns"
              :key="id"
              class="mod"
              :class="{ off: listHidden.includes(id) }"
            >
              <span class="mn" :class="{ off: listHidden.includes(id) }">
                {{ colLabel(id) }}
                <em>{{ colHint(id) }}</em>
              </span>
              <button
                class="icon-btn"
                :disabled="i === 0"
                title="上移"
                @click="moveListCol(id, -1)"
              >
                <Icon name="chevron" :size="13" class="up" />
              </button>
              <button
                class="icon-btn"
                :disabled="i === listColumns.length - 1"
                title="下移"
                @click="moveListCol(id, 1)"
              >
                <Icon name="chevron" :size="13" class="down" />
              </button>
              <button
                v-if="!colLocked(id)"
                class="icon-btn"
                :class="{ danger: listHidden.includes(id) }"
                :title="listHidden.includes(id) ? '显示出来' : '隐藏'"
                @click="toggleListCol(id)"
              >
                <Icon :name="listHidden.includes(id) ? 'eye' : 'x'" :size="13" />
              </button>
              <span v-else class="lock" title="姓名列是行标识，不能隐藏">必显</span>
            </div>
          </div>
          <div class="savebar">
            <button class="btn btn-sm" @click="resetListCols">恢复默认列</button>
            <span class="hint">当前显示 {{ LIST_COLUMNS.length - listHidden.length }} 列</span>
          </div>

          <h2 class="pt mt">身份证号打码</h2>
          <label class="row">
            <span class="rt">
              列表、详情里只显示中间带星
              <em>截图和投屏时不会外泄；关掉以后能看到完整号码</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: maskId }"
              role="switch"
              :aria-checked="maskId"
              @click="toggleMask(!maskId)"
            >
              <i />
            </button>
          </label>

          <h2 class="pt mt">顶部统计</h2>
          <p class="pd">三条数字要不要显示、显示哪几个都行；「人员」「异常」点一下就能筛出这一类。</p>
          <label v-for="o in STAT_OPTIONS" :key="o.key" class="row">
            <span class="rt">
              {{ o.label }}
              <em>{{ o.desc }}</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: statItems.includes(o.key) }"
              role="switch"
              :aria-checked="statItems.includes(o.key)"
              @click="toggleStat(o.key)"
            >
              <i />
            </button>
          </label>
          <p v-if="!statItems.length" class="hint">一条都不显示也没关系，侧栏只会剩筛选按钮。</p>

          <h2 class="pt mt">快捷筛选</h2>
          <p class="pd">下面两个是固定的快捷入口；「全部人员」永远在第一项，关不掉。</p>

          <label class="row">
            <span class="rt">
              缺身份证
              <em>单独一个「缺身份证」筛选，方便一次补全</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: sideMissing }"
              role="switch"
              :aria-checked="sideMissing"
              @click="sideMissing = !sideMissing; void persist()"
            >
              <i />
            </button>
          </label>

          <label class="row">
            <span class="rt">
              命名 / 号码异常
              <em>文件夹名不合规、号码位数不对的那批人</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: sideIssue }"
              role="switch"
              :aria-checked="sideIssue"
              @click="sideIssue = !sideIssue; void persist()"
            >
              <i />
            </button>
          </label>

          <h2 class="pt mt">筛选证件</h2>
          <p class="pd">
            勾上的证件会出现在左侧「筛选证件」多选列表里，可以多个一起勾（同时具备才留下）；取消勾选 = 从侧栏隐藏，证件本身和「证件处理」都不受影响。
          </p>
          <div class="typebar">
            <div class="tsearch">
              <Icon name="search" :size="13" />
              <input v-model="sideTypeQuery" placeholder="搜索证件类型" />
            </div>
            <span class="hint">已选 {{ sideCertTypes.length }}</span>
            <div class="grow" />
            <button class="btn btn-sm btn-ghost" @click="selectAllSideCerts">全选</button>
            <button class="btn btn-sm btn-ghost" @click="sideCertTypes = []; void persist()">
              全不选
            </button>
          </div>
          <div class="typelist">
            <label
              v-for="t in sideTypesShown"
              :key="t.name"
              class="typerow"
              :class="{ on: sideCertTypes.includes(t.name) }"
            >
              <input
                type="checkbox"
                :checked="sideCertTypes.includes(t.name)"
                @change="toggleSideCert(t.name)"
              />
              <span class="ellipsis">{{ t.name }}</span>
            </label>
            <p v-if="!sideTypesShown.length" class="hint" style="padding: 10px">没有匹配的类型</p>
          </div>
        </template>


        <!-- 启动 -->
        <template v-else-if="group === 'boot'">
          <h2 class="pt">后台与开机</h2>
          <p class="pd">
            这两项决定「窗口关了以后程序还在不在」。都关着就是老样子：点 × 直接退出。
          </p>
          <label class="row">
            <span class="rt">
              常驻后台
              <em>点 × 只把窗口收进右下角托盘，程序继续待命；托盘图标点一下叫回来，右键菜单里有「退出」</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: runInBackground }"
              role="switch"
              :aria-checked="runInBackground"
              @click="runInBackground = !runInBackground; void persist()"
            >
              <i />
            </button>
          </label>
          <label class="row mt">
            <span class="rt">
              开机自动启动
              <em>登录 Windows 后自动打开；只写当前用户的启动项，不需要管理员</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: autoStart }"
              role="switch"
              :aria-checked="autoStart"
              @click="autoStart = !autoStart; void persist()"
            >
              <i />
            </button>
          </label>
          <p class="hint mt">
            程序换了文件夹，启动项会自动改成新路径，不用重新勾。想按快捷键叫出主界面，
            去「快捷键与小窗」里绑一个「唤出主界面」。
          </p>
        </template>


        <!-- 录入小窗 -->
        <!-- 快捷键 -->
        <template v-else-if="group === 'keys'">
          <h2 class="pt">全局热键</h2>
          <p class="pd">
            点键位就能改：按下要用的键即可（单键、组合键都行），Esc 取消。
          </p>
          <div class="keys">
            <div class="keyrow">
              <button class="keycap" :class="{ rec: recording === 'insert' }" @click="startRec('insert')">
                {{ recording === 'insert' ? '按下新键…' : prettyCombo(hkInsert) }}
              </button>
              <span class="kmeta">
                <b>插入姓名</b>
                <em>把当前人员的姓名打进正在编辑的文档</em>
              </span>
            </div>
            <div class="keyrow">
              <button class="keycap" :class="{ rec: recording === 'mini' }" @click="startRec('mini')">
                {{ recording === 'mini' ? '按下新键…' : prettyCombo(hkMini) }}
              </button>
              <span class="kmeta">
                <b>开关小窗</b>
                <em>显示 / 收起右下角的录入小窗</em>
              </span>
            </div>
            <div class="keyrow">
              <button
                class="keycap"
                :class="{ rec: recording === 'main', empty: !hkMain && recording !== 'main' }"
                @click="startRec('main')"
              >
                {{ recording === 'main' ? '按下新键…' : hkMain ? prettyCombo(hkMain) : '点这里绑定' }}
              </button>
              <span class="kmeta">
                <b>唤出主界面</b>
                <em>常驻后台或窗口最小化时，一按就回到名单列表；不绑就不占系统热键</em>
              </span>
              <button v-if="hkMain" class="kdel" @click="hkMain = ''; void persist()">清除</button>
            </div>
          </div>

          <h2 class="pt2">生成后套标题样式</h2>
          <p class="pd">
            生成文档后套「姓名标题」「证件名标题」样式的两个键，跟「启用快捷键绑定」开关放在一块儿，
            在<b>「证件处理」面板右侧 → 生成设置 → 功能</b>里改（点键帽就能换键，也能清除）。
          </p>
          <h2 class="pt mt">录入小窗</h2>
          <p class="pd">右下角那个小窗，用来在 Word / WPS 里快速填名字；关掉不影响快捷键。</p>
          <label class="row">
            <span class="rt">
              打开小窗
              <em>显示主界面当前选中的人；关掉不影响快捷键</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: miniOn }"
              role="switch"
              :aria-checked="miniOn"
              @click="toggleMini(!miniOn)"
            >
              <i />
            </button>
          </label>

        </template>



        <!-- 局域网共享 -->
        <template v-else-if="group === 'share'">
          <h2 class="pt">局域网共享</h2>
          <p class="pd">
            在这台电脑上开一个小网站：同一个 Wi-Fi 下，手机、平板、别的电脑用浏览器打开就能看名单、生成证件汇编。
            数据和生成都在本机做，手机只是个显示器。
          </p>

          <label class="row">
            <span class="rt">
              开启共享
              <em>关掉就立刻停止监听，端口让出来</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: shareOn }"
              role="switch"
              :aria-checked="shareOn"
              @click="shareOn = !shareOn"
            >
              <i />
            </button>
          </label>

          <div class="row">
            <span class="rt">
              端口
              <em>1024-65535，被占用就换一个</em>
            </span>
            <input v-model.number="sharePort" class="txt sm" type="number" min="1024" max="65535" />
          </div>

          <div class="row">
            <span class="rt">
              访问口令
              <em>别人打开网址要先输这个；换口令后已登录的手机会失效</em>
            </span>
            <input
              v-model="sharePassword"
              class="txt sm"
              placeholder="如 zj2026"
              spellcheck="false"
              @change="commitSharePassword"
            />
            <button class="btn btn-sm btn-ghost" @click="randomPassword">随机</button>
          </div>

          <label class="row">
            <span class="rt">
              允许无口令访问
              <em>同一内网、确定没有外人才勾</em>
            </span>
            <button
              type="button"
              class="switch"
              :class="{ on: shareAnonymous }"
              role="switch"
              :aria-checked="shareAnonymous"
              @click="shareAnonymous = !shareAnonymous"
            >
              <i />
            </button>
          </label>

          <p class="hint">
            改完自动保存并重启监听（约半秒），和别的设置一样，不用点按钮。
            <span v-if="shareBusy" class="is-warn">正在应用…</span>
            <span v-if="sharePortError" class="is-bad">{{ sharePortError }}</span>
          </p>

          <div v-if="shareStatus.running" class="share-on">
            <b>正在共享</b>
            <p class="hint">手机连同一个 Wi-Fi，浏览器打开下面任一地址：</p>
            <div v-for="u in shareStatus.urls" :key="u" class="urlrow">
              <code>{{ u }}</code>
              <button class="btn btn-sm btn-ghost" @click="copyText(u); say('地址已复制')">复制</button>
            </div>
            <p class="hint">
              第一次连不上，多半是 Windows 防火墙弹窗被关掉了：允许「专用网络」再试。
            </p>
          </div>
          <p v-else class="hint mt">现在没在共享。</p>
        </template>

        <!-- 证件处理：证件对齐 + 默认证件类型 + 标题样式说明 -->
        <template v-else-if="group === 'm-gen'">
          <h2 class="pt">证件处理</h2>
          <p class="pd">选类型 → 定映射 → 出 Word。这里放的是这个模块长期生效的设置。</p>

          <h2 class="pt mt">证件对齐</h2>
          <p class="pd">生成的 Word 里，证件图片这一块放在页面的什么位置。</p>
          <div class="seg3">
            <button
              v-for="o in [
                { k: 'left', t: '靠左' },
                { k: 'center', t: '居中' },
                { k: 'right', t: '靠右' },
              ]"
              :key="o.k"
              :class="{ on: docAlign === o.k }"
              @click="docAlign = o.k; void persist()"
            >
              {{ o.t }}
            </button>
          </div>

          <h2 class="pt mt">默认证件类型</h2>
          <p class="pd">
            证件处理、照片分类、反向匹配三个面板打开时，默认勾选这里选中的类型。一个都不选就全部空着，
            每次自己挑。
          </p>
          <div class="typebar">
            <div class="tsearch">
              <Icon name="search" :size="13" />
              <input v-model="typeQuery" placeholder="搜索证件类型" />
            </div>
            <span class="hint">已选 {{ defaultTypes.length }} / {{ certTypes.length }}</span>
            <div class="grow" />
            <button class="btn btn-sm btn-ghost" @click="defaultTypes = []; void persist()">
              全不选
            </button>
          </div>
          <div class="typelist">
            <label
              v-for="t in shownTypes"
              :key="t.name"
              class="typerow"
              :class="{ on: defaultTypes.includes(t.name) }"
            >
              <input
                type="checkbox"
                :checked="defaultTypes.includes(t.name)"
                @change="toggleDefaultType(t.name)"
              />
              <span class="ellipsis">{{ t.name }}</span>
            </label>
            <p v-if="!shownTypes.length" class="hint" style="padding: 10px">没有匹配的类型</p>
          </div>

          <h2 class="pt mt">生成后套标题样式</h2>
          <p class="pd">
            生成文档后套「姓名标题」「证件名标题」样式的两个键，跟「启用快捷键绑定」开关放在一块儿，
            在<b>「证件处理」面板右侧 → 生成设置 → 功能</b>里改（点键帽就能换键，也能清除）。
            当前：姓名标题 {{ prettyCombo(settings.titleKeyName || '') || '未设' }} ·
            证件名标题 {{ prettyCombo(settings.titleKeyCert || '') || '未设' }}。
          </p>
        </template>



        <!-- 文件与数据 -->
        <template v-else-if="group === 'files'">
          <h2 class="pt">文件与数据</h2>
          <p class="pd">名单和证件在你选的那个文件夹里；程序目录只放配置和日志。改完即存。</p>

          <div class="dirbox">
            <div class="dirhd">
              <span class="rt">
                名单目录
                <em>证件从哪读；「证件处理」的证件位置、「反向匹配」的目标目录都取这个路径</em>
              </span>
              <button class="btn btn-sm" :disabled="!settings.rootDir" @click="openPath(settings.rootDir)">
                <Icon name="folder" :size="13" />打开
              </button>
            </div>
            <PathPicker
              :model-value="settings.rootDir"
              kind="dir"
              placeholder="把名单文件夹拖进来，或点「选择…」"
              @picked="switchRoot"
            />
            <div class="recent">
              <span class="rlabel">常用路径</span>
              <span v-if="!rootRecent.length" class="hint">选过的目录会记在这里</span>
              <button
                v-for="p in rootRecent"
                :key="p"
                type="button"
                class="chip"
                :class="{ on: p === settings.rootDir }"
                :title="p"
                @click="switchRoot(p)"
              >
                <Icon name="folder" :size="12" />
                <span class="chn">{{ baseName(p) }}</span>
                <span class="chx" title="从列表移除，不动磁盘上的文件夹" @click.stop="removeRecent(p)">
                  <Icon name="x" :size="11" />
                </span>
              </button>
            </div>
            <p class="hint">
              点一下常用路径立刻切换并保存，下次启动就是这条；× 只是从列表移除，不动磁盘上的文件夹。最多记 {{ MAX_RECENT }} 个。换完主界面会立刻重读。
            </p>
          </div>

          <div class="row">
            <span class="rt">
              证件汇编保存位置
              <em>「证件处理」生成的 .docx 存这里；留空 = 程序自己的 data\export</em>
              <em class="mono ellipsis" :title="exportDir">{{ exportDir || '程序目录 data\export' }}</em>
            </span>
            <button class="btn btn-sm" @click="pickExportDir">
              <Icon name="folder" :size="13" />选择
            </button>
            <button
              v-if="exportDir"
              class="btn btn-sm btn-ghost"
              @click="exportDir = ''; void persist()"
            >
              恢复默认
            </button>
          </div>

          <div class="row">
            <span class="rt">
              材料归位目标目录
              <em>照片分类 / 反向匹配把图放到哪；留空 = 名单目录</em>
              <em class="mono ellipsis" :title="intakeDest">{{ intakeDest || '名单目录（默认）' }}</em>
            </span>
            <button class="btn btn-sm" @click="pickIntakeDest">
              <Icon name="folder" :size="13" />选择
            </button>
            <button
              v-if="intakeDest"
              class="btn btn-sm btn-ghost"
              @click="intakeDest = ''; void persist()"
            >
              恢复默认
            </button>
          </div>

          <div class="row">
            <span class="rt">
              数据目录
              <em class="mono ellipsis" :title="info.dataRoot">{{ info.dataRoot || '尚未创建' }}</em>
            </span>
            <button class="btn btn-sm" :disabled="!info.dataRoot" @click="openPath(info.dataRoot)">
              <Icon name="folder" :size="13" />打开
            </button>
          </div>
          <div class="notice">
            <Icon name="info" :size="13" />
            <span>
              程序不做自动备份。要备份就把名单目录整个复制一份；配置只有
              <code class="mono">settings.json</code> 一个文件，拷走就够。
            </span>
          </div>
        </template>

        <!-- 换行替换：呼出 / 收起小窗的全局热键 -->
        <template v-else-if="group === 'm-newline'">
          <h2 class="pt">换行替换</h2>
          <p class="pd">{{ moduleHint('newline') }}</p>

          <h2 class="pt mt">呼出 / 收起小窗的快捷键</h2>
          <p class="pd">
            按一下这个键，桌面小窗就出来并切到「换行替换」；再按一下收起来（和点小窗右上角 ×、按 Esc 同一扇窗）。
            单键、组合键都行，留空 = 不占系统热键，只在面板上点「桌面小窗」打开。
          </p>
          <div class="keys">
            <div class="keyrow">
              <button
                class="keycap"
                :class="{ rec: recording === 'newline', empty: !hkNewline && recording !== 'newline' }"
                @click="startRec('newline')"
              >
                {{
                  recording === 'newline'
                    ? '按下新键…'
                    : hkNewline
                      ? prettyCombo(hkNewline)
                      : '点这里绑定'
                }}
              </button>
              <span class="kmeta">
                <b>呼出 / 收起换行替换小窗</b>
                <em>在任意程序里按都生效；小窗置顶、不进任务栏，可切换「分列」页签</em>
              </span>
              <button v-if="hkNewline" class="kdel" @click="hkNewline = ''; void persist()">
                清除
              </button>
            </div>
          </div>

        </template>

        <!-- 关于 -->
        <template v-else>
          <h2 class="pt">关于</h2>
          <p class="pd">证件管家 · 人员名单与证件台账工具</p>
          <div class="row">
            <span class="rt">
              版本
              <em>{{ info.version || '0.1.0' }} · {{ info.portable ? '便携版（数据跟在文件夹里）' : '安装版（数据在用户目录）' }}</em>
            </span>
          </div>
          <p class="hint mt">
            这是单机程序，不联网。配色、启动、快捷键、共享、目录都在左边对应分组里。
          </p>
        </template>

        <p v-if="note" class="hint is-bad mt">{{ note }}</p>
      </section>
    </div>

    <template #footer>
      <span class="hint">改完即存，不用点保存</span>
      <div class="grow" />
      <button class="btn btn-primary" @click="close">完成</button>
    </template>
  </WindowShell>
</template>

<style scoped>
/* 局域网共享：运行状态块 */
.share-on {
  margin-top: 10px;
  padding: 12px 14px;
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--accent) 8%, transparent);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.share-on b {
  font-size: var(--fs-sm);
  color: var(--accent);
}
.urlrow {
  display: flex;
  align-items: center;
  gap: 8px;
}
.urlrow code {
  flex: 1;
  min-width: 0;
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-mini);
  background: var(--field);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  user-select: text;
}
.txt {
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs);
  outline: none;
}
.txt:focus {
  border-color: var(--accent);
}
.txt.sm {
  width: 128px;
}

.typebar {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 8px;
}
.tsearch {
  position: relative;
  display: flex;
  align-items: center;
  gap: 6px;
  height: var(--ctl-h);
  padding: 0 9px;
  width: 220px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-dim);
}
.tsearch input {
  flex: 1;
  min-width: 0;
  border: 0;
  background: transparent;
  color: var(--text);
  font-size: var(--fs);
  outline: none;
}
.seg3 {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: calc(var(--radius-ctl) + 2px);
  background: color-mix(in srgb, var(--card) 45%, transparent);
}
.seg3 button {
  height: 26px;
  padding: 0 14px;
  border: 0;
  border-radius: var(--radius-mini);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
}
.seg3 button.on {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  color: var(--text);
}
.typelist {
  /* 别被上面的说明挤扁：给个下限，再让它在窗口矮时自己滚 */
  flex: none;
  min-height: 220px;
  max-height: 320px;
  overflow-y: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  padding: 4px;
  background: var(--field);
}
.typerow {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: var(--radius-mini);
  font-size: var(--fs-sm);
  color: var(--text-sub);
  cursor: pointer;
}
.typerow:hover {
  background: var(--card-hi);
}
.typerow.on {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.grow {
  flex: 1;
}
/* 键位卡：左边一个像样的键帽，右边名称 + 说明，清场按钮在最右 */
.keys {
  flex: none;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--card) 55%, transparent);
  overflow: hidden;
}
.keyrow {
  display: grid;
  grid-template-columns: 136px 1fr auto;
  align-items: center;
  gap: 12px;
  padding: 10px 14px;
}
.keyrow + .keyrow {
  border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
}
.keycap {
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--border-hi);
  border-bottom-width: 2px;
  border-radius: 8px;
  background: var(--card-hi);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  letter-spacing: 0.04em;
  cursor: pointer;
  transition: border-color 0.14s, color 0.14s, background 0.14s, transform 0.08s;
}
.keycap:hover {
  border-color: color-mix(in srgb, var(--accent) 70%, var(--border-hi));
  color: var(--accent);
}
.keycap:active {
  transform: translateY(1px);
  border-bottom-width: 1px;
}
.keycap.empty {
  border-style: dashed;
  color: var(--text-dim);
  font-family: inherit;
  letter-spacing: 0;
}
.keycap.rec {
  border-color: var(--accent);
  border-style: solid;
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--text);
  font-family: inherit;
}
.kmeta {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}
.kmeta b {
  font-size: var(--fs);
  font-weight: 500;
  color: var(--text);
}
.kmeta em {
  font-style: normal;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.kdel {
  border: 0;
  background: transparent;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  padding: 5px 8px;
  border-radius: 7px;
  cursor: pointer;
}
.kdel:hover {
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 14%, transparent);
}
.wrap {
  display: flex;
  height: 100%;
  min-height: 0;
}

/* 左导航 */
.nav {
  width: 200px;
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px 10px 12px;
  scrollbar-width: thin;
  background: var(--panel);
  border-right: 1px solid var(--border);
  overflow-y: auto;
  min-height: 0;
}
.nsearch {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 9px;
  margin-bottom: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-dim);
  transition: border-color 0.14s;
}
.nsearch:focus-within {
  border-color: var(--accent);
}
.nsearch input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font-size: var(--fs-sm);
}
.nclr {
  flex: none;
  display: inline-flex;
  border: 0;
  padding: 0;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
}
.nclr:hover {
  color: var(--text);
}
.sres {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 7px 10px;
  border: 0;
  border-radius: var(--radius-ctl);
  background: transparent;
  text-align: left;
  cursor: pointer;
  transition: background 0.14s;
}
.sres:hover {
  background: var(--card);
}
.srg {
  font-size: 11px;
  color: var(--text-dim);
}
.srt {
  font-size: var(--fs-sm);
  color: var(--text);
}
/* 分段标题：通用 / 功能模块 */
.nsec {
  flex: none;
  margin: 10px 8px 3px;
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.08em;
  color: var(--text-dim);
}
.nsec:first-of-type {
  margin-top: 4px;
}
.nitem {
  flex: none;
  display: flex;
  align-items: center;
  gap: 9px;
  height: 32px;
  padding: 0 8px;
  border: 0;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  text-align: left;
  transition: background 0.14s, color 0.14s;
}
.nitem .nic {
  flex: none;
  width: 22px;
  height: 22px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 6px;
  background: color-mix(in srgb, var(--text) 7%, transparent);
  color: var(--text-dim);
  transition: background 0.14s, color 0.14s;
}
.nitem:hover {
  background: color-mix(in srgb, var(--text) 5%, transparent);
  color: var(--text);
}
.nitem:hover .nic {
  color: var(--text-sub);
}
.nitem.on {
  background: color-mix(in srgb, var(--accent) 15%, transparent);
  color: var(--text);
  font-weight: 500;
}
.nitem.on .nic {
  background: var(--accent);
  color: var(--on-accent);
}
.nl {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* 该模块在侧栏里被隐藏了：设置导航里仍可点，压暗 + 名字上加删除线 */
.nitem.off {
  opacity: 0.5;
}
.nitem.off .nl {
  text-decoration: line-through;
}
.nitem.off.on {
  opacity: 1;
}
.tip {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  padding: 8px 10px;
}
.grow {
  flex: 1;
}

/* 右内容 */
.pane {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  padding: 22px 28px 36px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
}
/* 内容不铺满整行：窗口拉宽时行也不会被拉成一长条（设置项本来就不多，620 够读） */
.pane > * {
  width: 100%;
  max-width: 620px;
}
.pt {
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
}
/* 每组第一行是页标题：放大一档，跟下面的分节标题拉开层次 */
.pane > h2.pt:first-child {
  font-size: 18px;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.35;
  margin-bottom: -2px;
}
/* 每一节之间拉一条细线，页面不再是一堆段落糊在一起 */
.pt.mt {
  margin-top: 8px;
  padding-top: 18px;
  border-top: 1px solid var(--border);
}
/* 从搜索跳过来时标题闪一下，知道落点在哪 */
.pane h2.flash {
  animation: secflash 1.6s ease-out;
}
@keyframes secflash {
  0%,
  25% {
    background: color-mix(in srgb, var(--accent) 26%, transparent);
    box-shadow: 0 0 0 5px color-mix(in srgb, var(--accent) 26%, transparent);
  }
  100% {
    background: transparent;
    box-shadow: 0 0 0 5px transparent;
  }
}
.pt2 {
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
  margin-top: 8px;
  padding-top: 18px;
  border-top: 1px solid var(--border);
  width: 100%;
}
.pd {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.7;
  margin-bottom: 4px;
}

/* 配色卡：卡内色块全走 var，卡片自己挂 data-theme 就能局部取色 */
.themes {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}
.tcard {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--bg);
  color: var(--text-sub);
  text-align: left;
  cursor: pointer;
  transition: border-color 0.14s, transform 0.14s;
}
.tcard:hover {
  border-color: var(--border-hi);
  transform: translateY(-1px);
}
.tcard.on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent) inset;
}
.sw {
  flex: none;
  display: grid;
  grid-template-columns: 1.6fr 1fr 1fr;
  grid-template-rows: 30px 9px;
  gap: 4px;
}
.sw i {
  border-radius: var(--radius-mini);
  border: 1px solid var(--border);
}
.s1 {
  grid-row: span 2;
  background: var(--card);
}
.s2 {
  background: var(--panel);
}
.s3 {
  background: var(--accent);
  border-color: transparent;
}
.s4 {
  grid-column: span 2;
  background: var(--field);
}
.tn {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text);
}
.tcard.on .tn {
  color: var(--accent);
}
.td {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 设置行 */
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
  transition: border-color 0.14s;
}
.row:hover {
  border-color: var(--border-hi);
}
/* 启动界面四选一 */
.picks {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.pick {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 0.14s, opacity 0.14s;
}
.pick:hover {
  border-color: var(--border-hi);
}
.pick.on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent) inset;
}
.pick.dim {
  opacity: 0.5;
}
.pick .dot {
  flex: none;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  border: 1px solid var(--border-hi);
  display: flex;
  align-items: center;
  justify-content: center;
}
.pick.on .dot {
  border-color: var(--accent);
}
.pick.on .dot i {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
}
.pick .rt {
  flex: 1;
}
.pick .pk {
  flex: none;
  color: var(--accent);
}

.rt {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text);
}.rt em {
  font-style: normal;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  line-height: 1.6;
}
em.mono {
  max-width: 100%;
  user-select: text;
}

/* 快捷键 */
.keys {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.key-row {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.key-row kbd {
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  color: var(--text);
  padding: 2px 7px;
  border: 1px solid var(--border-hi);
  border-bottom-width: 2px;
  border-radius: var(--radius-mini);
  background: var(--card);
}
.key-row .kd {
  margin-left: 6px;
  color: var(--text-sub);
}

/* 名单目录：输入框 + 常用路径 chips */
.dirbox {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.dirhd {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}
.recent {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.rlabel {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  margin-right: 2px;
}
.chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 220px;
  height: 26px;
  padding: 0 5px 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--card);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
}
.chip:hover {
  border-color: var(--border-hi);
  color: var(--text);
}
.chip.on {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--text);
}
.chip .chn {
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.chip .chx {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  color: var(--text-dim);
}
.chip .chx:hover {
  background: color-mix(in srgb, var(--text) 14%, transparent);
  color: var(--text);
}

.notice {
  display: flex;
  gap: 7px;
  align-items: flex-start;
  padding: 9px 11px;
  border-radius: var(--radius-box);
  border: 1px solid var(--border);
  background: color-mix(in srgb, var(--panel) 60%, transparent);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  line-height: 1.7;
}
.notice svg {
  color: var(--info);
  margin-top: 3px;
  flex: none;
}
.mt {
  margin-top: 4px;
}

/* 开关 */
.switch {
  flex: none;
  width: 34px;
  height: 20px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: var(--panel);
  padding: 0;
  cursor: pointer;
  position: relative;
  transition: background 0.16s, border-color 0.16s;
}
.switch i {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--text-dim);
  transition: transform 0.16s, background 0.16s;
}
.switch.on {
  background: color-mix(in srgb, var(--accent) 45%, transparent);
  border-color: var(--accent);
}
.switch.on i {
  transform: translateX(14px);
  background: var(--text);
}

/* ---------------- 应用管理 ---------------- */
.field {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.fl {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.sel {
  flex: 1;
  min-width: 0;
  height: var(--ctl-h);
}

/* 模块列表：名字 + 归组下拉 + 上移/下移/隐藏 */
.mods {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.mod {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.mn {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
  font-size: var(--fs-sm);
  color: var(--text);
}
.mn em {
  font-style: normal;
  font-size: var(--fs-xs, 11px);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mn.off {
  opacity: 0.45;
  text-decoration: line-through;
}
.mod.off {
  border-style: dashed;
}
/* 锁死列（姓名）右边的「必显」标记，占位跟眼睛按钮一样宽 */
.lock {
  flex: none;
  width: 28px;
  text-align: center;
  font-size: 11px;
  color: var(--text-dim);
}
.mini {
  flex: none;
  width: 86px;
  height: 26px;
  font-size: var(--fs-sm);
}
.icon-btn.up svg,
.icon-btn .up {
  transform: rotate(180deg);
}
.icon-btn.danger {
  color: var(--danger);
}

/* 分组背景：一组一行，左边组名，中间一排背景方案，右边 ↑ ↓ 删 */
.groups {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.grow-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.gn {
  flex: none;
  width: 74px;
  padding-top: 5px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.styles {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.sbtn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--card);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  transition: border-color 0.14s, background 0.14s;
}
.sbtn:hover {
  border-color: var(--border-hi);
  color: var(--text);
}
.sbtn.on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent) inset;
  color: var(--text);
}
.sbtn .sw {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--sw, var(--accent));
}
.sbtn .sw.none {
  background: transparent;
  border: 1px dashed var(--border-hi);
}
.gacts {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
}

.savebar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}
.savebar .hint {
  margin: 0;
}
</style>
