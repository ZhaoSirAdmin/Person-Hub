<script setup lang="ts">
/**
 * 共享页的「人员名单」：手机、平板、别的电脑用浏览器打开时看的只读名单。
 *
 * 能做的：搜索（同一套语法）、快捷筛选、证件多选（同时具备）、排序、点人看证件缩略图/大图。
 * 不能做的：新增 / 编辑 / 删除 / 改类型 —— 这些写命令在主机 Rust 白名单里本来就没放行，
 * 这里也不摆按钮（只读）。名单目录以主机 settings.json 为准，前端不传目录。
 */
import { computed, onUnmounted, reactive, ref, watch } from 'vue'
import Icon from './Icon.vue'
import type { Cert, FilterKey, Person, SideFilter } from '../types'
import { maskIdCard } from '../lib/format'
import { readImage } from '../api/sys'
import { copyText } from '../lib/clipboard'

const props = defineProps<{
  persons: Person[]
  total: number
  counts: Record<string, number>
  filters: SideFilter[]
  filter: FilterKey
  certFilters: { name: string; count: number }[]
  certPicks: string[]
  search: string
  maskId: boolean
}>()

const emit = defineEmits<{
  'update:search': [string]
  'update:filter': [FilterKey]
  'toggle-cert': [string]
  'clear-certs': []
}>()

type SortKey = 'name' | 'certs' | 'updated'
const SORTS: { k: SortKey; t: string }[] = [
  { k: 'name', t: '姓名' },
  { k: 'certs', t: '证件数' },
  { k: 'updated', t: '最近更新' },
]
const sortKey = ref<SortKey>('name')

const rows = computed(() => {
  // 主界面传进来的 persons 已按姓名排好（多词「或」搜索还按输入顺序分了组），
  // 默认「姓名」排序时原样用，别再排一遍把分组打乱
  if (sortKey.value === 'name') return props.persons
  const arr = [...props.persons]
  if (sortKey.value === 'certs') arr.sort((a, b) => b.certs.length - a.certs.length)
  else arr.sort((a, b) => b.updated - a.updated)
  return arr
})

const hasCond = computed(
  () => !!props.search.trim() || props.certPicks.length > 0 || props.filter !== 'all'
)

function clearAll() {
  emit('update:search', '')
  emit('clear-certs')
  emit('update:filter', 'all')
}

const copied = ref<'' | 'ok' | 'bad'>('')
let copiedTimer = 0
async function copyList() {
  if (!rows.value.length) return
  const ok = await copyText(rows.value.map((p) => p.dirName).join('\n'))
  copied.value = ok ? 'ok' : 'bad'
  window.clearTimeout(copiedTimer)
  copiedTimer = window.setTimeout(() => (copied.value = ''), 1600)
}

function onSearch(e: Event) {
  emit('update:search', (e.target as HTMLInputElement).value)
}

const idShow = (id: string) => (props.maskId ? maskIdCard(id) : id || '—')
const isIssue = (p: Person) => p.issues.length > 0

/* ------------------------------ 只读详情 + 证件缩略图 ------------------------------ */

const openDir = ref('')
const openPerson = computed(() => props.persons.find((p) => p.dirName === openDir.value) ?? null)

const thumbs = reactive<Record<string, string>>({})
const thumbErr = reactive<Record<string, string>>({})

async function loadThumbs(p: Person) {
  // 一屏最多先载 40 张，手机流量别吓人
  for (const c of p.certs.slice(0, 40)) {
    if (!c.previewable) {
      thumbErr[c.path] = '不能预览'
      continue
    }
    if (thumbs[c.path]) continue
    try {
      const d = await readImage(c.path, 360)
      thumbs[c.path] = d.dataUrl
    } catch {
      thumbErr[c.path] = '读取失败'
    }
  }
}

watch(openPerson, (p) => {
  bigSrc.value = ''
  bigName.value = ''
  if (p) void loadThumbs(p)
})

const bigSrc = ref('')
const bigName = ref('')
const bigLoading = ref(false)
/** 大图请求序号：快速连点多张图时，只认最后一次请求的结果 */
let bigSeq = 0

async function showBig(c: Cert) {
  if (!c.previewable) return
  const seq = ++bigSeq
  bigName.value = c.certType || c.fileName
  bigSrc.value = thumbs[c.path] || ''
  bigLoading.value = !bigSrc.value
  try {
    const d = await readImage(c.path, 1800)
    if (seq === bigSeq) bigSrc.value = d.dataUrl
  } catch {
    /* 大图读不到就保留缩略图 */
  } finally {
    if (seq === bigSeq) bigLoading.value = false
  }
}

function closeBig() {
  bigSeq++
  bigName.value = ''
  bigSrc.value = ''
  bigLoading.value = false
}

onUnmounted(() => window.clearTimeout(copiedTimer))
</script>

<template>
  <div class="sl">
    <div class="sl-top">
      <div class="sbox">
        <Icon name="search" :size="15" />
        <input
          :value="search"
          placeholder="搜索姓名 / 证件 / 身份证号"
          spellcheck="false"
          autocomplete="off"
          @input="onSearch"
        />
        <button v-if="search" class="clr" title="清空" @click="emit('update:search', '')">
          <Icon name="x" :size="12" />
        </button>
      </div>

      <div class="frow">
        <button
          v-for="f in filters"
          :key="f.key"
          class="fchip"
          :class="[f.tone, { on: filter === f.key }]"
          @click="emit('update:filter', f.key)"
        >
          <span class="dot" />
          {{ f.label }}
          <em>{{ counts[f.key] ?? 0 }}</em>
        </button>
        <button v-if="hasCond" class="fchip clear" @click="clearAll">清空条件</button>
      </div>

      <div v-if="certFilters.length" class="crow">
        <span class="clabel">筛选证件<span v-if="certPicks.length"> · 同时具备</span></span>
        <div class="cwrap">
          <button
            v-for="c in certFilters"
            :key="c.name"
            class="cchip"
            :class="{ on: certPicks.includes(c.name) }"
            @click="emit('toggle-cert', c.name)"
          >
            <span class="cb"><Icon v-if="certPicks.includes(c.name)" name="check" :size="10" /></span>
            {{ c.name }}
            <em>{{ c.count }}</em>
          </button>
        </div>
      </div>

      <div class="mrow">
        <span>显示 {{ rows.length }} / {{ total }} 人</span>
        <div class="mright">
          <button
            class="copybtn"
            :class="{ ok: copied === 'ok', bad: copied === 'bad' }"
            :disabled="!rows.length"
            @click="copyList"
          >
            <Icon :name="copied === 'ok' ? 'check' : copied === 'bad' ? 'alert' : 'copy'" :size="12" />
            {{ copied === 'ok' ? '已复制' : copied === 'bad' ? '复制失败' : '复制名单' }}
          </button>
        <div class="sorts">
          <button
            v-for="s in SORTS"
            :key="s.k"
            :class="{ on: sortKey === s.k }"
            @click="sortKey = s.k"
          >
            {{ s.t }}
          </button>
        </div>
        </div>
      </div>
    </div>

    <div class="sl-list">
      <button v-for="p in rows" :key="p.dirName" type="button" class="pcard" @click="openDir = p.dirName">
        <span class="av">{{ (p.name || '?').slice(0, 1) }}</span>
        <span class="who">
          <span class="l1">
            <b>{{ p.name || '（缺姓名）' }}</b>
            <span v-if="isIssue(p)" class="badge bad">异常 {{ p.issues.length }}</span>
            <span v-else-if="p.missing.length" class="badge warn">缺 {{ p.missing.length }}</span>
          </span>
          <span class="l2 mono">{{ idShow(p.idCard) }}</span>
          <span class="l3">{{ p.types.slice(0, 4).join('、') || '还没有证件' }}</span>
        </span>
        <span class="cnt"><b>{{ p.certs.length }}</b><em>证件</em></span>
        <Icon name="chevron" :size="13" class="chev" />
      </button>

      <div v-if="!rows.length" class="empty">
        <Icon name="search" :size="22" />
        <b>没有符合条件的人</b>
        <span>{{ search ? `「${search}」没匹配到任何人` : '换个筛选条件试试' }}</span>
        <button v-if="hasCond" class="btn btn-sm" @click="clearAll">看全部人员</button>
      </div>
    </div>

    <!-- 某个人：只读详情（底部/居中弹出） -->
    <div v-if="openPerson" class="sheet-mask" @click.self="openDir = ''">
      <div class="sheet">
        <header>
          <span class="av">{{ (openPerson.name || '?').slice(0, 1) }}</span>
          <span class="sh-who">
            <b>{{ openPerson.name || '（缺姓名）' }}</b>
            <em class="mono">{{ idShow(openPerson.idCard) }}</em>
          </span>
          <span class="sh-cnt">{{ openPerson.certs.length }} 个证件</span>
          <button class="sh-x" title="关闭" @click="openDir = ''">
            <Icon name="x" :size="15" />
          </button>
        </header>
        <p v-if="isIssue(openPerson)" class="sline bad">异常：{{ openPerson.issues.join('；') }}</p>
        <p v-if="openPerson.missing.length" class="sline warn">
          缺少：{{ openPerson.missing.join('、') }}
        </p>
        <div v-if="openPerson.certs.length" class="grid">
          <button
            v-for="c in openPerson.certs"
            :key="c.path"
            type="button"
            class="thumb"
            :title="c.fileName"
            @click="showBig(c)"
          >
            <img v-if="thumbs[c.path]" :src="thumbs[c.path]" :alt="c.certType" />
            <span v-else class="ph">
              <Icon name="image" :size="16" />
              {{ thumbErr[c.path] || '读取中…' }}
            </span>
            <em>{{ c.certType || '未识别' }}</em>
          </button>
        </div>
        <p v-else class="no-cert">这个人的文件夹里还没有证件</p>
        <p class="sheet-foot">只读查看 · 需要修改请到电脑上的程序里操作</p>
      </div>
    </div>

    <!-- 看大图 -->
    <div v-if="bigName" class="big-mask" @click="closeBig">
      <img v-if="bigSrc" :src="bigSrc" :alt="bigName" @click.stop />
      <span v-else-if="bigLoading" class="big-load">正在读取大图…</span>
      <span v-else class="big-load">这张图暂时读不到</span>
      <div class="big-cap">{{ bigName }}</div>
    </div>
  </div>
</template>

<style scoped>
.sl {
  position: absolute;
  inset: 0;
  z-index: 50;
  display: flex;
  flex-direction: column;
  background: var(--bg);
  color: var(--text);
}

/* ---------------- 顶部：搜索 + 筛选 + 排序 ---------------- */
.sl-top {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px 9px;
  background: var(--panel);
  border-bottom: 1px solid var(--border);
}
.sl-top > * {
  width: 100%;
  max-width: 760px;
  margin-left: auto;
  margin-right: auto;
}
.sbox {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 36px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-dim);
}
.sbox:focus-within {
  border-color: var(--accent);
}
.sbox input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 14px;
}
.clr {
  flex: none;
  display: inline-flex;
  border: 0;
  background: none;
  padding: 2px;
  color: var(--text-dim);
  cursor: pointer;
}
.frow {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.fchip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: transparent;
  color: var(--text-sub);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
  white-space: nowrap;
}
.fchip em {
  font-style: normal;
  font-size: 12px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.fchip .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--text-dim);
}
.fchip.warn .dot {
  background: var(--warn);
}
.fchip.bad .dot {
  background: var(--danger);
}
.fchip.on {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 50%, transparent);
  color: var(--text);
  font-weight: 500;
}
.fchip.on .dot {
  background: var(--accent);
}
.fchip.on em {
  color: var(--text-sub);
}
.fchip.clear {
  color: var(--text-dim);
  border-style: dashed;
}
.crow {
  display: flex;
  align-items: flex-start;
  gap: 8px;
}
.clabel {
  flex: none;
  padding-top: 4px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.cwrap {
  display: flex;
  flex-wrap: nowrap;
  gap: 5px;
  min-width: 0;
  overflow-x: auto;
  padding-bottom: 2px;
  scrollbar-width: thin;
}
.cchip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 9px 0 6px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: transparent;
  color: var(--text-sub);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
  white-space: nowrap;
}
.cchip em {
  font-style: normal;
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.cchip .cb {
  width: 13px;
  height: 13px;
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--border-hi);
  border-radius: 3px;
  background: var(--field);
  color: var(--on-accent);
}
.cchip.on {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  border-color: color-mix(in srgb, var(--accent) 50%, transparent);
  color: var(--text);
}
.cchip.on .cb {
  background: var(--accent);
  border-color: var(--accent);
}
.mrow {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: var(--text-dim);
}
.mright {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  justify-content: flex-end;
}
.copybtn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-sub);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
  white-space: nowrap;
}
.copybtn:disabled {
  opacity: 0.45;
  cursor: default;
}
.copybtn.ok {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
}
.copybtn.bad {
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
  color: var(--danger);
}
.sorts {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
}
.sorts button {
  height: 24px;
  padding: 0 8px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}
.sorts button.on {
  background: var(--card-hi, var(--card));
  color: var(--text);
  font-weight: 500;
}

/* ---------------- 名单 ---------------- */
.sl-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 10px 12px 20px;
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.pcard {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  max-width: 760px;
  margin: 0 auto;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
  background: var(--card);
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color 0.14s;
}
.pcard:hover {
  border-color: var(--border-hi);
}
.av {
  flex: none;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
  font-size: 15px;
  font-weight: 600;
}
.who {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.l1 {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.l1 b {
  font-size: 15px;
  font-weight: 500;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.badge {
  flex: none;
  padding: 1px 6px;
  border-radius: 5px;
  font-size: 11px;
  line-height: 1.5;
}
.badge.bad {
  background: color-mix(in srgb, var(--danger) 18%, transparent);
  color: var(--danger);
}
.badge.warn {
  background: color-mix(in srgb, var(--warn) 18%, transparent);
  color: var(--warn);
}
.l2 {
  font-size: 12px;
  color: var(--text-sub);
  letter-spacing: 0.02em;
}
.l3 {
  font-size: 12px;
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cnt {
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  min-width: 30px;
  color: var(--text-dim);
  font-size: 11px;
}
.cnt b {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-sub);
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
}
.cnt em {
  font-style: normal;
}
.chev {
  flex: none;
  color: var(--text-dim);
  transform: rotate(-90deg);
}
.empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 40px 16px;
  color: var(--text-dim);
  font-size: 13px;
  text-align: center;
}
.empty b {
  color: var(--text-sub);
  font-size: 14px;
  font-weight: 500;
}
.empty .btn {
  margin-top: 8px;
}

/* ---------------- 详情浮层 ---------------- */
.sheet-mask {
  position: absolute;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: flex-end;
  justify-content: center;
  background: rgba(0, 0, 0, 0.5);
}
.sheet {
  width: 100%;
  max-width: 640px;
  max-height: 84%;
  overflow-y: auto;
  padding: 14px 14px 12px;
  background: var(--panel);
  border: 1px solid var(--border);
  border-bottom: 0;
  border-radius: 16px 16px 0 0;
  box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.35);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.sheet header {
  display: flex;
  align-items: center;
  gap: 10px;
}
.sh-who {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.sh-who b {
  font-size: 16px;
  font-weight: 600;
  color: var(--text);
}
.sh-who em {
  font-style: normal;
  font-size: 12.5px;
  color: var(--text-sub);
}
.sh-cnt {
  flex: none;
  font-size: 12px;
  color: var(--text-dim);
}
.sh-x {
  flex: none;
  width: 30px;
  height: 30px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.sh-x:hover {
  background: var(--card);
  color: var(--text);
}
.sline {
  margin: 0;
  padding: 7px 10px;
  border-radius: 8px;
  font-size: 12.5px;
  line-height: 1.6;
}
.sline.bad {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}
.sline.warn {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: var(--warn);
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 8px;
  padding: 2px 0 4px;
}
.thumb {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 0;
  border: 0;
  background: transparent;
  cursor: pointer;
  text-align: left;
  min-width: 0;
}
.thumb img,
.thumb .ph {
  width: 100%;
  aspect-ratio: 4 / 3;
  object-fit: cover;
  border-radius: var(--radius-ctl);
  border: 1px solid var(--border);
  background: var(--card);
}
.thumb img {
  display: block;
}
.thumb .ph {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  color: var(--text-dim);
  font-size: 11px;
}
.thumb em {
  font-style: normal;
  font-size: 12px;
  color: var(--text-sub);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.no-cert {
  margin: 4px 0;
  color: var(--text-dim);
  font-size: 13px;
}
.sheet-foot {
  margin: 2px 0 0;
  font-size: 11.5px;
  color: var(--text-dim);
  text-align: center;
}

/* ---------------- 大图 ---------------- */
.big-mask {
  position: absolute;
  inset: 0;
  z-index: 70;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 18px;
  background: rgba(0, 0, 0, 0.86);
}
.big-mask img {
  max-width: 100%;
  max-height: calc(100% - 36px);
  object-fit: contain;
  border-radius: 6px;
}
.big-load {
  color: #cfd3d8;
  font-size: 13px;
}
.big-cap {
  color: #cfd3d8;
  font-size: 13px;
}

@media (min-width: 720px) {
  .sheet-mask {
    align-items: center;
    padding: 24px;
  }
  .sheet {
    border-radius: 14px;
    border-bottom: 1px solid var(--border);
    max-height: 78%;
  }
}
</style>
