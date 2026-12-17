<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import Icon from './Icon.vue'
import PathPicker from './PathPicker.vue'
import { errText, isTauri } from '../api/client'
import { cardgenBootstrap } from '../api/cardgen'
import { applyIntake, planReverse, planSequence } from '../api/intake'
import { openDialog } from '../lib/dialog'
import { classifyDrop, dirOf } from '../lib/drop'
import type { CertType, IntakeItem, IntakeReport, Person, ToastItem } from '../types'

const props = defineProps<{
  root: string
  persons: Person[]
  selected: string
  /** 从主界面哪个按钮进来的：照片分类=sequence / 反向匹配=reverse */
  initialMode?: 'reverse' | 'sequence'
  /** 材料归位目标目录；空 = 名单目录 */
  dest?: string
  /** 打开时默认勾选的证件类型（设置里配），空 = 一个都不勾 */
  defaultTypes?: string[]
}>()
const emit = defineEmits<{
  close: []
  toast: [string, ToastItem['kind']]
  done: []
  'new-person': []
  /** 去设置里改目标目录（参数 = 要翻到的设置分组） */
  'open-settings': [string]
}>()

const srcDir = ref('')
// ?mode=sequence 只是浏览器里预览用；exe 里由主界面的按钮决定
const mode = ref<'reverse' | 'sequence'>(
  props.initialMode ??
    (new URLSearchParams(location.search).get('mode') === 'sequence' ? 'sequence' : 'reverse')
)
const defaultType = ref('')
/** 命名格式：填了只收匹配的图并按 {n} 排序（原版「照片分类」的规则），留空收全部 */
const namingFormat = ref('')
/** 直接拖进来的图片：非空时只处理这几张，不再扫整个目录 */
const srcFiles = ref<string[]>([])
/** 高级选项（命名格式 / 执行方式）默认收起 */
const advanced = ref(false)
/** 目标目录：只读显示。落到哪只认设置里的「材料归位目标目录」（空 = 名单目录），这里不给改 */
const destDir = computed(() => (props.dest ?? '').trim())
const destShown = computed(() => destDir.value || props.root)

const types = ref<CertType[]>([])
const checked = ref<Set<string>>(new Set())
const typeQuery = ref('')
const moveFile = ref(false)

const plan = ref<IntakeItem[] | null>(null)
const report = ref<IntakeReport | null>(null)
const busy = ref(false)

/** 按序号分配时，可以手贴一串「姓名+身份证号」（原版「照片分类」就是这么用的） */
const manualPeople = ref('')

/** 手输清单：一行一个，去空行 */
const peopleList = computed(() =>
  manualPeople.value
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean)
)

/** 手输里看着不像「姓名+身份证号」的行，先提示出来，别等生成计划才报错 */
const peopleBad = computed(() => peopleList.value.filter((l) => !l.includes('+')))

const COMMON = ['其他', '身份证正面', '身份证背面', '劳动合同', '保安员证+资格证', '无犯罪证明记录']

const dirs = computed(() => props.persons.map((p) => p.dirName))
const checkedList = computed(() =>
  types.value.filter((t) => checked.value.has(t.name)).map((t) => t.name)
)

/** 扁平清单 + 搜索过滤；只用于「看」，勾选顺序仍按清单原顺序走 */
const visibleTypes = computed(() => {
  const q = typeQuery.value.trim().toLowerCase()
  if (!q) return types.value
  return types.value.filter((t) => t.name.toLowerCase().includes(q))
})

const matched = computed(() => (plan.value ?? []).filter((p) => p.personDir))
const conflicts = computed(() => matched.value.filter((p) => p.conflict))
const unmatched = computed(() => (plan.value ?? []).filter((p) => !p.personDir))
/** 目标目录里还没有文件夹的人（认得出人，但图没地方放） */
const needDirItems = computed(() => matched.value.filter((p) => p.needsDir))
const needDirPeople = computed(() => new Set(needDirItems.value.map((p) => p.personDir)).size)
/** 其中名单里查无此人、要靠文件名「姓名+身份证号」现场新建的 */
const newPeople = computed(
  () => new Set(needDirItems.value.filter((p) => p.newPerson).map((p) => p.personDir)).size
)

const perPerson = computed(() => checkedList.value.length)
/** 手输了清单就按手输的人数算，否则按名单目录里的人 */
const peopleCount = computed(() => peopleList.value.length || dirs.value.length)
const capacity = computed(() => peopleCount.value * perPerson.value)

function toggleType(name: string) {
  const s = new Set(checked.value)
  if (s.has(name)) s.delete(name)
  else s.add(name)
  checked.value = s
  plan.value = null
}

function selectVisible() {
  const s = new Set(checked.value)
  for (const t of visibleTypes.value) s.add(t.name)
  checked.value = s
  plan.value = null
}

function clearAll() {
  checked.value = new Set()
  plan.value = null
}

/** 勾了几个类型里排第几 —— 序号模式就按这个顺序发 */
function orderOf(name: string) {
  const i = checkedList.value.indexOf(name)
  return i < 0 ? 0 : i + 1
}

function onSrc(path: string) {
  srcDir.value = path
  srcFiles.value = []
  plan.value = null
  report.value = null
}

/** 拖进来的是一堆图：记住它们，只处理这些 */
/** 把名单目录里的人全填进输入框（一行一个） */
function fillFromList() {
  manualPeople.value = dirs.value.join('\n')
  plan.value = null
  report.value = null
}

function onFiles(list: string[]) {
  srcFiles.value = list
  plan.value = null
  report.value = null
}

/** 照片分类 → 反向匹配：两步是连着做的，源文件夹不用重选，直接切过去 */
function goReverse() {
  setMode('reverse')
}

/** 切模式：源文件夹/散图留着（两步是连着做的），上一套计划作废 */
function setMode(next: 'reverse' | 'sequence') {
  if (mode.value === next) return
  mode.value = next
  // 换了模式，上一套计划就不作数了（列是按人的序号排的，反查是按文件认人）
  plan.value = null
  report.value = null
}

/**
 * 左侧「功能模块」在照片分类 / 反向匹配之间切：面板是同一个组件、不会重新挂载，
 * mode 只在初始化时读了一次 prop，所以这里得跟着 prop 走。
 */
watch(
  () => props.initialMode,
  (m) => {
    if (m) setMode(m)
  }
)

/* ------------------------------------------------------------------ 整个窗口都能接拖放
 *
 * 这个界面就一个能填的框（源文件夹；目标目录只读、只在设置里改），
 * 所以拖到窗口任何地方都算「拖进源文件夹」。以前只有路径框本身能接，拖到别处一点反应都没有。
 * 路径框上（.pp）照旧由 PathPicker 自己处理，这里不抢。
 */
const rootEl = ref<HTMLElement | null>(null)
const dropHot = ref(false)
let unDrop: (() => void) | undefined

/** 落点只要在当前窗口里就算（压在某条路径框 `.pp` 上时让给它自己的 PathPicker，别抢两次） */
function overPanel(pos?: { x: number; y: number }): boolean {
  if (!pos) return false
  const dpr = window.devicePixelRatio || 1
  const el = document.elementFromPoint(pos.x / dpr, pos.y / dpr)
  if (!el) return false
  return !el.closest('.pp')
}

/** 拖进来的文件夹当「源文件夹」；拖的是散图就只处理这几张（跟拖到路径框里一个待遇） */
async function dropToSrc(paths: string[]) {
  const { dirs, files } = await classifyDrop(paths)
  if (dirs.length) {
    onSrc(dirs[0])
    return
  }
  if (files.length) {
    onSrc(dirOf(files[0]))
    onFiles(files)
  }
}

async function doPlan() {
  if (!props.root) {
    emit('toast', '先选名单目录', 'bad')
    return
  }
  if (!srcDir.value) {
    emit('toast', '先选放散图的目录', 'bad')
    return
  }
  if (mode.value === 'sequence' && !checkedList.value.length) {
    emit('toast', '先勾几个证件类型，按序号分配要知道每人几张', 'bad')
    return
  }
  if (mode.value === 'sequence' && peopleBad.value.length) {
    emit('toast', `有 ${peopleBad.value.length} 行不是「姓名+身份证号」`, 'bad')
    return
  }
  busy.value = true
  report.value = null
  try {
    plan.value =
      mode.value === 'reverse'
        ? await planReverse(
            props.root,
            srcDir.value,
            defaultType.value.trim(),
            namingFormat.value.trim(),
            srcFiles.value
          )
        : await planSequence(
            props.root,
            srcDir.value,
            dirs.value,
            checkedList.value,
            peopleList.value,
            namingFormat.value.trim(),
            srcFiles.value
          )
    const n = (plan.value ?? []).filter((p) => p.personDir).length
    emit('toast', `计划：${n} 个能归位，${(plan.value ?? []).length - n} 个对不上`, n ? 'ok' : 'info')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  } finally {
    busy.value = false
  }
}

/** 目标已有同名文件时，让用户自己决定：跳过 / 覆盖 / 改名另存（原版「反向匹配」就是这么问的） */
async function askConflict(n: number): Promise<'skip' | 'overwrite' | 'copy' | null> {
  const r = await openDialog<{ key: string }>('choice', {
    title: '目标已有同名文件',
    lines: [
      `有 ${n} 张图，目标文件夹里已经存在同名文件。`,
      '跳过：保留原来的，新图不动',
      '覆盖：用新图替换旧图（旧图直接删掉）',
      '改名另存：旧的留着，新图存成「… (2).png」',
    ],
    choices: [
      { key: 'skip', label: '跳过' },
      { key: 'overwrite', label: '覆盖', tone: 'danger' },
      { key: 'copy', label: '改名另存', tone: 'primary' },
    ],
  })
  const k = r?.key
  if (k === 'skip' || k === 'overwrite' || k === 'copy') return k
  return null
}

/** 认得出是谁、但目标目录里没有 TA 的文件夹 —— 先问一句，别让人看着「完成 0 个」发懵 */
async function askCreateDirs(n: number): Promise<'create' | 'skip' | null> {
  const extra = newPeople.value
    ? `其中 ${newPeople.value} 个名单里没有，会按文件名里的「姓名+身份证号」新建。`
    : ''
  const r = await openDialog<{ key: string }>('choice', {
    title: '有些人的文件夹还不存在',
    lines: [
      `有 ${n} 个人的文件夹在目标目录里找不到，他们的图没地方放。${extra}`,
      '创建：在目标目录里按「姓名+身份证号」建好，再把这批图放进去',
      '跳过：这些人这次不动，其余照常归位',
    ],
    choices: [
      { key: 'skip', label: '跳过这些人' },
      { key: 'create', label: '创建文件夹并继续', tone: 'primary' },
    ],
  })
  const k = r?.key
  if (k === 'create' || k === 'skip') return k
  return null
}

async function doApply() {
  if (!plan.value) return
  let items = plan.value.filter((p) => p.personDir && p.targetName)
  if (!items.length) {
    emit('toast', '没有可执行的行', 'bad')
    return
  }
  let createDirs = false
  if (items.some((p) => p.needsDir)) {
    const pick = await askCreateDirs(needDirPeople.value)
    if (!pick) return
    if (pick === 'create') {
      createDirs = true
    } else {
      items = items.filter((p) => !p.needsDir)
      emit('toast', `跳过 ${needDirPeople.value} 个没有文件夹的人`, 'info')
      if (!items.length) return
    }
  }
  const conflictCount = items.filter((p) => p.conflict).length
  let onConflict: 'skip' | 'overwrite' | 'copy' = 'skip'
  if (conflictCount) {
    const pick = await askConflict(conflictCount)
    if (!pick) return
    onConflict = pick
  }
  busy.value = true
  try {
    report.value = await applyIntake(props.root, items, {
      moveFile: moveFile.value,
      onConflict,
      // 手输清单里的人可能还没文件夹（换了目标目录时也可能一个都没建），执行时补建
      createDirs: createDirs || (mode.value === 'sequence' && peopleList.value.length > 0),
    })
    emit(
      'toast',
      `完成 ${report.value.done} 个，跳过 ${report.value.skipped} 个`,
      report.value.failed.length ? 'info' : 'ok'
    )
    if (report.value.failed.length) {
      emit('toast', `${report.value.failed.length} 个失败，见左侧清单`, 'bad')
    }
    plan.value = null
    emit('done')
  } catch (e) {
    emit('toast', errText(e), 'bad')
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  // 面板级拖放：拖到哪儿都算拖进源文件夹
  if (isTauri()) {
    try {
      const { getCurrentWebview } = await import('@tauri-apps/api/webview')
      unDrop = await getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload
        if (p.type === 'over' || p.type === 'enter') {
          dropHot.value = overPanel(p.position)
          return
        }
        if (p.type === 'leave') {
          dropHot.value = false
          return
        }
        if (p.type === 'drop') {
          dropHot.value = false
          if (!overPanel(p.position)) return
          const paths = p.paths ?? []
          if (paths.length) void dropToSrc(paths)
        }
      })
    } catch {
      /* 浏览器预览里没有拖放事件 */
    }
  }
  try {
    const b = await cardgenBootstrap(props.root)
    types.value = b.types
    // 默认勾选由设置决定；没配就一个都不勾，让用户自己挑
    const want = props.defaultTypes ?? []
    const s = new Set<string>()
    for (const n of want) if (b.types.some((t) => t.name === n)) s.add(n)
    checked.value = s
  } catch {
    /* 类型读不到不影响反查模式 */
  }
  // 浏览器里看界面用（dev 专用）：?plan=1 直接出一版计划，免得每次手点
  if (import.meta.env.DEV && new URLSearchParams(location.search).get('plan') === '1') {
    srcDir.value = 'D:\\示例数据\\散图'
    await doPlan()
  }
})

onUnmounted(() => {
  unDrop?.()
})
</script>

<template>
  <div class="intake" ref="rootEl" :class="{ 'drop-hot': dropHot }">
    <header class="ghead">
      <div class="t">
        <Icon name="folder" :size="15" />
        <b>{{ mode === 'reverse' ? '反向匹配' : '照片分类' }}</b>
        <span class="hint">{{
          mode === 'reverse' ? '从文件反查这个人是谁，放回他的文件夹' : '把一堆照片按序号分给各人'
        }}</span>
      </div>
      <div class="grow" />
      <span v-if="!root" class="hint is-bad">还没选名单目录，点右上角关闭回人员列表选一个</span>
      <button
        v-if="mode === 'sequence'"
        class="btn btn-sm btn-primary"
        title="照片分完接着做反向匹配：按文件名把人认出来，放回各自的文件夹（源文件夹不用重选）"
        @click="goReverse"
      >
        <Icon name="swap" :size="13" />反向匹配
      </button>
      <button class="btn btn-sm" title="建一个新的「姓名+身份证号」文件夹" @click="emit('new-person')">
        <Icon name="plus" :size="13" />新建人员
      </button>
      <button class="icon-btn" title="关闭" @click="emit('close')">
        <Icon name="x" :size="16" />
      </button>
    </header>

    <div class="top">
      <div class="paths">
        <div class="pline">
          <span class="plabel">{{ mode === 'reverse' ? '待匹配' : '源文件夹' }}</span>
          <div class="pctl">
            <PathPicker
              :model-value="srcDir"
              kind="dir"
              accept-files
              placeholder="把「一堆散图」或文件夹拖进来，或点选择…"
              @picked="onSrc"
              @files="onFiles"
            />
            <p v-if="srcFiles.length" class="hint">
              只处理拖进来的 {{ srcFiles.length }} 张图
              <button class="tlink" @click="srcFiles = []; plan = null">改成整个文件夹</button>
            </p>
          </div>
        </div>
        <div class="pline">
          <span class="plabel">目标目录</span>
          <div class="pctl">
            <div class="destrow">
              <!-- 只读：落到哪只认设置里的「材料归位目标目录」，这里不给改也不给拖 -->
              <div class="ro" :title="destShown">
                <Icon name="folder" :size="13" class="roico" />
                <span class="ellipsis mono">{{ destShown || '还没选名单目录' }}</span>
              </div>
              <button
                class="btn btn-sm btn-ghost"
                title="目标目录只能在设置里改"
                @click="emit('open-settings', 'files')"
              >
                <Icon name="gear" :size="12" />去设置里改
              </button>
            </div>
            <p class="hint desthint">
              {{ destDir ? '按设置里的目标目录' : '未单独设置，落到名单目录' }}；要换地方去「设置 → 文件与数据 → 材料归位目标目录」
            </p>
          </div>
        </div>
      </div>
    </div>

    <div class="body">
      <aside class="cfg">
        <div v-if="mode === 'reverse'" class="sect">
          <label class="field-label">文件名里找不到证件类型时，用哪个</label>
          <input v-model="defaultType" class="input" placeholder="如：其他（可留空）" />
          <div class="chips">
            <button
              v-for="t in COMMON"
              :key="t"
              class="chip pick"
              :class="{ on: defaultType.trim() === t }"
              @click="defaultType = t"
            >
              {{ t }}
            </button>
          </div>
          <p class="hint">
            带 18 位身份证号的最稳；姓名重名的会标出来让你手工处理。
          </p>
        </div>

        <div v-if="mode === 'reverse'" class="sect">
          <label class="field-label">认得的文件名（举例）</label>
          <div class="eg mono">张三-身份证正面.png</div>
          <div class="eg mono">张三+110101********4258-劳动合同.png</div>
          <div class="eg mono">110101********4258.png</div>
          <p class="hint">
            类型取最后一个「-」后面的部分；认不出就用上面填的默认类型。
          </p>
        </div>

        <div v-else class="sect seqsec">
          <div class="sechd">
            <label class="field-label">证件类型（第 1 张 = 第一个打勾的）</label>
            <span class="chip is-info">每人 {{ perPerson }} 张</span>
          </div>
          <p class="hint">每人 {{ perPerson }} 张 · 一共能放 {{ capacity }} 张</p>

          <div class="tbox">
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
              <button class="tlink" @click="selectVisible">
                {{ typeQuery.trim() ? '选中结果' : '全选' }}
              </button>
              <button class="tlink" @click="clearAll">清空</button>
            </div>
            <div class="tlist scroll-y">
              <label
                v-for="t in visibleTypes"
                :key="t.name"
                class="trow"
                :class="{ on: checked.has(t.name) }"
              >
                <input
                  type="checkbox"
                  :checked="checked.has(t.name)"
                  @change="toggleType(t.name)"
                />
                <span v-if="orderOf(t.name)" class="idx">{{ orderOf(t.name) }}</span>
                <span class="ellipsis">{{ t.name }}</span>
              </label>
              <p v-if="!visibleTypes.length" class="hint" style="padding: 10px">
                没有匹配「{{ typeQuery }}」的类型
              </p>
            </div>
          </div>
        </div>

        <div v-if="report" class="ok">
          <div class="okhd"><Icon name="check" :size="14" />已执行</div>
          <p class="hint">完成 {{ report.done }} · 跳过 {{ report.skipped }}</p>
          <p v-for="(f, i) in report.failed.slice(0, 8)" :key="i" class="hint is-bad">{{ f }}</p>
        </div>
      </aside>

      <section class="plan">
        <!-- 照片分类的输入框：原版就在主区顶部，一行一个「姓名+身份证号」 -->
        <div v-if="mode === 'sequence'" class="namebox">
          <div class="sechd">
            <label class="field-label-lg">请输入姓名+身份证号（每行一个）</label>
            <div class="grow" />
            <span v-if="peopleList.length" class="chip is-ok">{{ peopleList.length }} 人</span>
            <button
              class="btn btn-sm btn-ghost"
              :disabled="!dirs.length"
              title="把名单目录里的人全部填进来，一行一个"
              @click="fillFromList"
            >
              填入名单 {{ dirs.length }} 人
            </button>
            <button
              class="btn btn-sm btn-ghost"
              :class="{ on: advanced }"
              title="命名格式、执行方式（默认收起）"
              @click="advanced = !advanced"
            >
              <Icon :name="advanced ? 'chevron-up' : 'chevron-down'" :size="13" />高级选项
            </button>
          </div>

          <div v-if="advanced" class="advbox">
            <div class="fmtrow">
              <span class="plabel">命名格式</span>
              <input
                v-model="namingFormat"
                class="input"
                placeholder="{n}"
                spellcheck="false"
              />
              <span class="hint">填了只收匹配的图并按 {n} 排序，如「图片 {n}」；留空收全部图</span>
            </div>
            <div class="fmtrow">
              <span class="plabel">执行方式</span>
              <div class="chips">
                <button
                  class="chip pick"
                  :class="{ on: !moveFile }"
                  title="原图留着，目标文件夹里放一份副本"
                  @click="moveFile = false"
                >
                  复制
                </button>
                <button
                  class="chip pick"
                  :class="{ on: moveFile }"
                  title="原图直接挪进目标文件夹，源目录里就没有了"
                  @click="moveFile = true"
                >
                  移动
                </button>
              </div>
              <span class="hint">{{
                moveFile ? '原图会被挪走，源目录里不再保留' : '原图保留，只在目标文件夹里放副本'
              }}</span>
            </div>
          </div>

          <textarea
            v-model="manualPeople"
            class="input area names"
            placeholder="例：&#10;李四+110101********1234&#10;王五+440301********1234"
            spellcheck="false"
          />
          <p v-if="peopleBad.length" class="hint is-bad">
            有 {{ peopleBad.length }} 行没有「+」，应该是「姓名+身份证号」
          </p>
          <p v-else-if="peopleList.length" class="hint">
            按这 {{ peopleList.length }} 人发；名单目录里还没有的，执行时自动建文件夹
          </p>
          <p v-else class="hint">
            留空就按名单目录里的人发；身份证号不用校验，只用来命名文件夹
          </p>
        </div>

        <div class="phd">
          <span>计划</span>
          <span class="chip is-ok">可归位 {{ matched.length }}</span>
          <span
            v-if="needDirPeople"
            class="chip is-info"
            :title="
              newPeople
                ? `其中 ${newPeople} 人名单里没有，会按文件名里的「姓名+身份证号」新建`
                : '执行前会问你要不要建'
            "
          >
            需建文件夹 {{ needDirPeople }} 人
          </span>
          <span v-if="conflicts.length" class="chip is-warn">冲突 {{ conflicts.length }}</span>
          <span v-if="unmatched.length" class="chip is-bad">对不上 {{ unmatched.length }}</span>
          <div class="grow" />
          <button class="btn btn-sm" :disabled="busy" @click="doPlan">
            <Icon name="search" :size="13" />生成计划
          </button>
          <button
            class="btn btn-sm btn-primary"
            :disabled="busy || !plan || !matched.length"
            @click="doApply"
          >
            <Icon name="download" :size="13" />执行
          </button>
        </div>

        <div class="scroll-y list">
          <div v-if="!plan" class="empty">
            <div class="ecard">
              <span class="eico"><Icon name="folder" :size="20" /></span>
              <b>三步把散图放回各人文件夹</b>
              <ol>
                <li><i>1</i><span>选放着散图的文件夹（整个文件夹拖进来也行）</span></li>
                <li>
                  <i>2</i>
                  <span v-if="mode === 'reverse'">按文件名反查：文件名里带姓名或身份证号就能对上</span>
                  <span v-else>按序号分配：左侧勾几个类型，每人就按顺序拿几张</span>
                </li>
                <li><i>3</i><span>点「生成计划」，核对 文件 → 谁 → 新名字，再执行</span></li>
              </ol>
              <p class="hint">
                名单里 {{ dirs.length }} 人 · 已勾 {{ checkedList.length }} 个类型<template
                  v-if="mode === 'sequence'"
                >，最多能放 {{ capacity }} 张</template>
              </p>
              <p v-if="!dirs.length" class="hint is-bad">
                名单里还没有人：右上角「新建人员」先建一个「姓名+身份证号」文件夹。
              </p>
            </div>
          </div>
          <template v-else>
            <div
              v-for="(it, i) in plan"
              :key="i"
              class="row"
              :class="{ bad: !it.personDir, warn: it.conflict || it.needsDir }"
            >
              <span class="fn ellipsis" :title="it.src || it.fileName">{{ it.fileName || '—' }}</span>
              <span class="arrow">→</span>
              <span class="who ellipsis">{{ it.personName || '—' }}</span>
              <span class="tn ellipsis mono" :title="it.targetName">{{ it.targetName || it.note }}</span>
              <span class="st">
                <template v-if="it.conflict"><span class="chip is-warn">冲突</span></template>
                <template v-else-if="it.newPerson"
                  ><span class="chip is-info" title="名单里没有这个人，执行时按文件名新建"
                    >新建人员</span
                  ></template
                >
                <template v-else-if="it.needsDir"
                  ><span class="chip is-info" title="目标里没有这个人的文件夹，执行前会问">建文件夹</span></template
                >
                <template v-else-if="!it.personDir"><span class="chip is-bad">未匹配</span></template>
                <template v-else><span class="chip is-ok">就位</span></template>
              </span>
            </div>
          </template>
        </div>
        <p v-if="plan && unmatched.length" class="foot">
          对不上的那些：文件名里既没有名单里的姓名，也没有身份证号。改个名再来，或者手工归位。
        </p>
      </section>
    </div>
  </div>
</template>

<style scoped>
.advbox {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--card) 50%, transparent);
}
.advbox .fmtrow .plabel {
  width: 56px;
}
.btn.on {
  border-color: var(--accent);
  color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}
.intake {
  position: absolute;
  inset: 0;
  z-index: 55;
  display: flex;
  flex-direction: column;
  background: var(--bg);
}
/* 拖拽悬停：整块面板亮个边，提示「松手就填到源文件夹」 */
.intake.drop-hot {
  box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--accent) 70%, transparent);
}
.ghead {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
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
  font-size: var(--fs);
}
.grow {
  flex: 1;
}

.top {
  flex: none;
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 8px var(--pad);
  border-bottom: 1px solid var(--border);
}
/* 两行路径：待匹配/源文件夹（可拖选）+ 目标目录（只读，只认设置里的「材料归位目标目录」）
   原版「反向匹配」「照片分类」都是这么摆的，目标目录明写出来，不用猜图放哪去了 */
.paths {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.pline {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  min-width: 0;
}
.plabel {
  flex: none;
  width: 62px;
  height: var(--ctl-h);
  display: flex;
  align-items: center;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  white-space: nowrap;
}
.pctl {
  flex: 1;
  min-width: 0;
}
.ro {
  display: flex;
  align-items: center;
  gap: 7px;
  height: var(--ctl-h);
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  min-width: 0;
  user-select: text;
}
.roico {
  flex: none;
  color: var(--text-dim);
}
.destrow {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.destrow > :first-child {
  flex: 1;
  min-width: 0;
}
/* 只读的目标目录：路径太长时省略，别把右边的「去设置里改」挤掉 */
.destrow .ro .ellipsis {
  flex: 1;
  min-width: 0;
}
.desthint {
  margin: 4px 0 0;
}
.fmtrow {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.fmtrow .input {
  width: 180px;
  flex: none;
  height: 28px;
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
}
.fmtrow .hint {
  flex: 1;
  min-width: 0;
}
.body {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: 1px;
  background: var(--border);
}
.cfg {
  width: 360px;
  flex: none;
  background: var(--bg);
  padding: var(--pad);
  display: flex;
  flex-direction: column;
  gap: 12px;
  overflow-y: auto;
}
.sect {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.sechd {
  display: flex;
  align-items: center;
  gap: 8px;
}
.sechd .field-label,
.sechd .field-label-lg {
  flex: 1;
  min-width: 0;
}

/* 姓名+身份证号输入框：放主区顶部，跟原版「照片分类」一样一眼能看见 */
.namebox {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px var(--pad);
  border-bottom: 1px solid var(--border);
  background: var(--bg);
}
.namebox .names {
  height: 96px;
  resize: vertical;
  padding: 8px 10px;
  font-family: var(--font-mono);
  font-size: var(--fs);
  line-height: 1.8;
}
.eg {
  padding: 3px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-mini);
  background: var(--field);
  font-size: var(--fs);
  color: var(--text-sub);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.pick {
  cursor: pointer;
  height: 22px;
}
.pick.on {
  background: color-mix(in srgb, var(--accent) 24%, transparent);
  border-color: var(--accent);
  color: var(--text);
}

/* 类型选择：搜索固定在框内顶部，列表自己滚动（原来搜索框压在列表上被裁） */
.tbox {
  position: relative;
  display: flex;
  flex-direction: column;
  min-height: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  overflow: hidden;
}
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
  padding: 2px 8px;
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
.tbox::after {
  content: '';
  position: absolute;
  left: 1px;
  right: 1px;
  bottom: 1px;
  height: 14px;
  pointer-events: none;
  border-radius: 0 0 var(--radius-ctl) var(--radius-ctl);
  background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--field) 92%, transparent));
}
.tlist {
  /* 高度跟着窗口走：小窗口别把下面的「执行方式」挤出可视区
     （540 = 上面的散图目录 + 手输名单 + 搜索 + 执行方式 + 标题栏那一圈） */
  max-height: clamp(120px, calc(100vh - 540px), 300px);
  overflow-y: auto;
  padding: 4px;
}
.trow {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: var(--fs);
  color: var(--text-sub);
  padding: 3px 5px;
  border-radius: var(--radius-mini);
  cursor: pointer;
}
.trow:hover {
  background: var(--card);
  color: var(--text);
}
.trow.on {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}
.idx {
  flex: none;
  min-width: 28px;
  height: 28px;
  padding: 0 6px;
  border-radius: 14px;
  background: var(--accent);
  color: var(--on-accent);
  font-size: var(--fs);
  line-height: 28px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}
input[type='checkbox'],
input[type='radio'] {
  accent-color: var(--accent);
  margin: 0;
  flex: none;
}
.chk {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  cursor: pointer;
}
.ok {
  border: 1px solid color-mix(in srgb, var(--ok) 40%, var(--border));
  background: color-mix(in srgb, var(--ok) 8%, transparent);
  border-radius: var(--radius-box);
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.okhd {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--ok);
  font-size: var(--fs-sm);
  font-weight: 600;
}

.plan {
  flex: 1;
  min-width: 0;
  background: var(--bg);
  display: flex;
  flex-direction: column;
}
.phd {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px var(--pad);
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.phd .btn {
  flex: none;
}
.list {
  flex: 1;
  min-height: 0;
  padding: 8px var(--pad);
}
.empty {
  height: 100%;
  display: grid;
  place-items: center;
  padding: 20px;
}
.ecard {
  max-width: 420px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 18px 20px;
  border: 1px dashed var(--border-hi);
  border-radius: var(--radius-box);
  background: color-mix(in srgb, var(--panel) 45%, transparent);
}
.eico {
  width: 34px;
  height: 34px;
  display: grid;
  place-items: center;
  border-radius: 10px;
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
}
.ecard b {
  font-size: var(--fs);
}
.ecard ol {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.ecard li {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  line-height: 1.5;
}
.ecard li i {
  flex: none;
  width: 26px;
  height: 26px;
  margin-top: 1px;
  border-radius: 50%;
  background: var(--card-hi);
  color: var(--text-sub);
  font-size: var(--fs);
  font-style: normal;
  line-height: 26px;
  text-align: center;
}
.row {
  display: grid;
  grid-template-columns: minmax(120px, 1.1fr) 16px 90px minmax(160px, 1.6fr) 64px;
  align-items: center;
  gap: 8px;
  padding: 5px 6px;
  border-radius: var(--radius-mini);
  font-size: var(--fs);
}
.row:hover {
  background: var(--card);
}
.row.bad .fn,
.row.bad .tn {
  color: var(--text-dim);
}
.row.warn .tn {
  color: var(--warn);
}
.fn {
  color: var(--text);
}
.arrow {
  color: var(--text-dim);
  text-align: center;
}
.who {
  color: var(--text-sub);
}
.tn {
  color: var(--text-sub);
}
.st {
  text-align: right;
}
.foot {
  flex: none;
  padding: 0 var(--pad) 10px;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
</style>
