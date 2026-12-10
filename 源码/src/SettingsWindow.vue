<script setup lang="ts">
/**
 * 设置窗口（独立小窗，左侧导航 + 右侧内容）。
 *
 * 为什么改成左右结构：设置项会一直加（配色、显示、小窗、数据、以后还有导出/快捷键/更新…），
 * 原来从上到下排一长条，加到七八项就要滚，找东西全靠记。左边一列分组，加多少都不挤。
 *
 * 改完即存：没有「保存」按钮，点完就落盘 + 通知主窗口立刻生效。
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { listen } from '@tauri-apps/api/event'
import WindowShell from './components/WindowShell.vue'
import Icon from './components/Icon.vue'
import { errText, isTauri } from './api/client'
import { cardgenBootstrap } from './api/cardgen'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { appInfo, hotkeysApply, loadSettings, openPath, saveSettings } from './api/sys'
import { shareApply, shareGetStatus, type ShareStatus } from './api/sys'
import { miniHide, miniOpen } from './api/sys'
import { miniState, settingsHide } from './api/panes'
import { applyTheme, cachedTheme, THEMES, type ThemeKey } from './lib/theme'
import { copyText } from './lib/clipboard'
import type { Settings } from './types'

type GroupKey = 'look' | 'side' | 'work' | 'keys' | 'share' | 'files' | 'about'

const GROUPS: { key: GroupKey; label: string; icon: string; desc: string }[] = [
  { key: 'look', label: '外观与显示', icon: 'palette', desc: '配色、打码' },
  { key: 'side', label: '侧栏', icon: 'users', desc: '统计与筛选项' },
  { key: 'work', label: '证件处理', icon: 'wand', desc: '默认类型、对齐' },
  { key: 'keys', label: '快捷键与小窗', icon: 'eye', desc: '热键、标题键、小窗' },
  { key: 'share', label: '局域网共享', icon: 'external', desc: '手机浏览器访问' },
  { key: 'files', label: '文件与数据', icon: 'folder', desc: '目录与备份' },
  { key: 'about', label: '关于', icon: 'info', desc: '版本' },
]

const group = ref<GroupKey>('look')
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
const titleKeyName = ref('ctrl+1')
const titleKeyCert = ref('ctrl+2')
/** 正在录哪一条 */
const recording = ref<'insert' | 'mini' | 'tname' | 'tcert' | null>(null)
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

/** 落盘 + 告诉主窗口：配色 / 打码变了，立刻跟着变 */
async function persist() {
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
      hotkeyInsert: hkInsert.value,
      hotkeyMini: hkMini.value,
      docAlign: docAlign.value,
      titleKeyName: titleKeyName.value,
      titleKeyCert: titleKeyCert.value,
      sideMissing: sideMissing.value,
      sideIssue: sideIssue.value,
      sideCertTypes: sideCertTypes.value,
      statItems: statItems.value,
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
      })
    }
  } catch (e) {
    say(`没能保存：${errText(e)}`)
  }
}

/** 侧栏的目录框去掉后，换名单目录的入口收到这里 */
async function pickRootDir() {
  const p = await openDialog({ directory: true, multiple: false, title: '选名单目录' })
  if (typeof p !== 'string') return
  try {
    const disk = await loadSettings().catch(() => settings.value)
    const next = { ...disk, rootDir: p }
    settings.value = next
    await saveSettings(next)
    if (isTauri()) {
      const { emit } = await import('@tauri-apps/api/event')
      await emit('settings-changed', { rootDir: p })
    }
    say('名单目录已切换')
  } catch (e) {
    say(`没能保存：${errText(e)}`)
  }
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

/** ctrl+alt+n → Ctrl+Alt+N */
function pretty(key: string) {
  return key
    .split('+')
    .map((p) => (p.length === 1 ? p.toUpperCase() : p.charAt(0).toUpperCase() + p.slice(1)))
    .join('+')
}

function startRec(which: 'insert' | 'mini' | 'tname' | 'tcert') {
  recording.value = which
}

/** 录键：至少两个修饰键 + 一个普通键，Esc 取消 */
async function onRecordKey(e: KeyboardEvent) {
  if (!recording.value) return
  e.preventDefault()
  e.stopPropagation()
  if (e.key === 'Escape') {
    recording.value = null
    return
  }
  const k = e.key.toLowerCase()
  if (['control', 'alt', 'shift', 'meta'].includes(k)) return
  const which = recording.value
  const mods: string[] = []
  if (e.ctrlKey) mods.push('ctrl')
  if (e.altKey) mods.push('alt')
  if (e.shiftKey) mods.push('shift')
  if (e.metaKey) mods.push('meta')
  // 全局热键要两个修饰键（否则会把系统里单个 Alt/Ctrl 组合抢走）；
  // 套样式那两个键是发给 WPS 的，Alt+1 这种一个修饰键也允许
  const need = which === 'insert' || which === 'mini' ? 2 : 1
  if (mods.length < need) {
    say(need === 2 ? '全局热键至少要有两个修饰键，比如 Ctrl + Alt + N' : '要带一个修饰键，比如 Alt + 1')
    return
  }
  const combo = [...mods, k].join('+')
  recording.value = null
  if (which === 'insert') hkInsert.value = combo
  else if (which === 'mini') hkMini.value = combo
  else if (which === 'tname') {
    titleKeyName.value = combo
    await persist()
    return
  } else {
    titleKeyCert.value = combo
    await persist()
    return
  }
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
  if (g && GROUPS.some((x) => x.key === g)) group.value = g as GroupKey
  try {
    const s = await loadSettings()
    settings.value = s
    theme.value = applyTheme(s.theme)
    maskId.value = s.maskId
    defaultTypes.value = s.defaultCertTypes ?? []
    exportDir.value = s.exportDir ?? ''
    intakeDest.value = s.intakeDest ?? ''
    hkInsert.value = s.hotkeyInsert || 'ctrl+alt+n'
    hkMini.value = s.hotkeyMini || 'ctrl+alt+m'
    docAlign.value = s.docAlign || 'center'
    titleKeyName.value = s.titleKeyName || 'ctrl+1'
    titleKeyCert.value = s.titleKeyCert || 'ctrl+2'
    sideMissing.value = s.sideMissing ?? true
    sideIssue.value = s.sideIssue ?? true
    sideCertTypes.value = s.sideCertTypes ?? ['保安员证']
    statItems.value = s.statItems ?? ['people', 'certs', 'issue']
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
})

onMounted(() => {
  window.addEventListener('keydown', onRecordKey, true)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onRecordKey, true)
  unMini?.()
  unMini2?.()
  unSync?.()
})
</script>

<template>
  <WindowShell title="设置" resizable :pad="false" @close="close">
    <div class="wrap">
      <nav class="nav">
        <button
          v-for="g in GROUPS"
          :key="g.key"
          class="nitem"
          :class="{ on: group === g.key }"
          @click="group = g.key"
        >
          <Icon :name="g.icon" :size="15" />
          <span class="nl">{{ g.label }}</span>
        </button>
        <div class="grow" />
        <p class="tip">改完即存</p>
      </nav>

      <section class="pane">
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
          <h2 class="pt mt">显示</h2>
          <label class="row">
            <span class="rt">
              身份证号打码
              <em>列表、详情里只显示中间带星，截图和投屏时不会外泄</em>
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
          <p class="hint mt">关掉以后能看到完整号码；重新打开不影响已生成的文件。</p>

        </template>

        <!-- 侧栏筛选 -->
        <template v-else-if="group === 'side'">
          <h2 class="pt">侧栏</h2>
          <p class="pd">
            主界面左边那一列显示什么，全在这里配。改完立刻生效，不用重启。
          </p>

          <h2 class="pt">顶部统计</h2>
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

          <h2 class="pt mt">按证件看</h2>
          <p class="pd">
            勾哪个证件，左边就多一项同名筛选（比如勾「保安员证」，左边出现「保安员证」），点开就是有这个证件的那些人。
          </p>
          <div v-if="sideCertTypes.length" class="picked">
            <button
              v-for="t in sideCertTypes"
              :key="t"
              class="pchip"
              :title="`点掉就移除「${t}」这一项`"
              @click="toggleSideCert(t)"
            >
              {{ t }}<Icon name="x" :size="11" />
            </button>
          </div>
          <div class="typebar">
            <div class="tsearch">
              <Icon name="search" :size="13" />
              <input v-model="sideTypeQuery" placeholder="搜索证件类型" />
            </div>
            <span class="hint">已选 {{ sideCertTypes.length }}</span>
            <div class="grow" />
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


        <!-- 录入小窗 -->
        <!-- 快捷键 -->
        <template v-else-if="group === 'keys'">
          <h2 class="pt">全局热键</h2>
          <p class="pd">
            点键位就能改：按下新组合键即可，Esc 取消。全局热键至少要带两个修饰键；
            下面那两个「套样式」的键发给 WPS / Word，一个修饰键就行（比如 Alt+1）。
          </p>
          <div class="keys">
            <div class="keyrow">
              <button class="keycap" :class="{ rec: recording === 'insert' }" @click="startRec('insert')">
                {{ recording === 'insert' ? '按下新键…' : pretty(hkInsert) }}
              </button>
              <span class="kmeta">
                <b>插入姓名</b>
                <em>把当前人员的姓名打进正在编辑的文档</em>
              </span>
            </div>
            <div class="keyrow">
              <button class="keycap" :class="{ rec: recording === 'mini' }" @click="startRec('mini')">
                {{ recording === 'mini' ? '按下新键…' : pretty(hkMini) }}
              </button>
              <span class="kmeta">
                <b>开关小窗</b>
                <em>显示 / 收起右下角的录入小窗</em>
              </span>
            </div>
          </div>

          <h2 class="pt2">生成后套标题样式（快捷键绑定）</h2>
          <p class="pd">
            跟原程序一样：生成 .docx 后用 WPS / Word 打开，逐条选中「姓名」和「证件类型」标题，按下你在这里设的键，
            触发你在 WPS / Word 里绑好的格式。<b>所以要先在 WPS 里把想要的样式绑到某个快捷键（比如 alt+1），
            再到这里绑同一个键。</b>两个都不绑 = 不按任何键，只生成文件。
          </p>
          <div class="keys">
            <div class="keyrow">
              <button
                class="keycap"
                :class="{ rec: recording === 'tname', empty: !titleKeyName && recording !== 'tname' }"
                @click="startRec('tname')"
              >
                {{ recording === 'tname' ? '按下新键…' : titleKeyName ? pretty(titleKeyName) : '点这里绑定' }}
              </button>
              <span class="kmeta">
                <b>姓名标题</b>
                <em>比如 WPS 里的「一、张三」这一级</em>
              </span>
              <button v-if="titleKeyName" class="kdel" @click="titleKeyName = ''; void persist()">
                清除
              </button>
            </div>
            <div class="keyrow">
              <button
                class="keycap"
                :class="{ rec: recording === 'tcert', empty: !titleKeyCert && recording !== 'tcert' }"
                @click="startRec('tcert')"
              >
                {{ recording === 'tcert' ? '按下新键…' : titleKeyCert ? pretty(titleKeyCert) : '点这里绑定' }}
              </button>
              <span class="kmeta">
                <b>证件名标题</b>
                <em>比如「（一）身份证」这一级</em>
              </span>
              <button v-if="titleKeyCert" class="kdel" @click="titleKeyCert = ''; void persist()">
                清除
              </button>
            </div>
          </div>
          <p class="hint mt">
            开关在「证件处理」面板右侧的「功能 → 启用快捷键绑定」。关掉就不会打开 Word，只生成文件。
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

        <!-- 数据 -->
        <!-- 生成：默认证件类型 + 输出位置 -->
        <template v-else-if="group === 'work'">
          <h2 class="pt">证件对齐</h2>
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

          <h2 class="pt2">默认证件类型</h2>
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

        </template>



        <!-- 文件与数据 -->
        <template v-else-if="group === 'files'">
          <h2 class="pt">文件与数据</h2>
          <p class="pd">名单和证件在你选的那个文件夹里；程序目录只放配置和日志。改完即存。</p>

          <div class="row">
            <span class="rt">
              名单目录
              <em>证件从哪读；侧栏里那块目录框已去掉，换目录在这里选</em>
              <em class="mono ellipsis" :title="settings.rootDir">{{ settings.rootDir || '还没选' }}</em>
            </span>
            <button class="btn btn-sm btn-primary" @click="pickRootDir">
              <Icon name="folder" :size="13" />选择
            </button>
            <button class="btn btn-sm" :disabled="!settings.rootDir" @click="openPath(settings.rootDir)">
              <Icon name="folder" :size="13" />打开
            </button>
          </div>
          <p class="hint mt">换完主界面会立刻重读，不用重启。</p>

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
          <div class="row">
            <span class="rt">
              运行方式
              <em>单机运行，不联网、不驻留托盘，点 × 就退出</em>
            </span>
          </div>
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

/* 已选证件：点一下就移除，比去列表里找更快 */
.picked {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 8px;
}
.pchip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 24px;
  padding: 0 8px;
  border: 1px solid var(--accent);
  border-radius: 12px;
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--text);
  font-size: var(--fs-sm);
  cursor: pointer;
}
.pchip:hover {
  background: color-mix(in srgb, var(--accent) 26%, transparent);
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
  width: 168px;
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px 8px;
  background: var(--panel);
  border-right: 1px solid var(--border);
}
.nitem {
  display: flex;
  align-items: center;
  gap: 9px;
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  text-align: left;
  transition: background 0.14s, color 0.14s, border-color 0.14s;
}
.nitem:hover {
  background: var(--card);
  color: var(--text);
}
.nitem.on {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  border-color: color-mix(in srgb, var(--accent) 42%, transparent);
  color: var(--text);
}
.nitem.on svg {
  color: var(--accent);
}
.nl {
  flex: 1;
  min-width: 0;
}
.tip {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  padding: 6px 10px;
}
.grow {
  flex: 1;
}

/* 右内容 */
.pane {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  padding: 18px 20px 32px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.pt {
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
}
.pt2 {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text);
  margin-top: 8px;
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
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--field);
}
.rt {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text);
}
.rt em {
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
</style>
