<script setup lang="ts">
/**
 * 对话框窗口的宿主：一个窗口装所有弹窗。
 *
 * 为什么不每种弹窗建一个窗口：每多一个窗口就多一份 WebView 开销和几百毫秒的创建时间。
 * 这里按 kind 换组件、换尺寸，窗口本身一直复用，关掉只是隐藏。
 *
 * 高度不是写死的：渲染完量一次真实内容高度再调 setSize，
 * 这样「确认删除」不会留一大片空白，「规范命名」也不会被挤成滚动条。
 */
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window'
import ConfirmDialog from './components/ConfirmDialog.vue'
import ChoiceDialog from './components/ChoiceDialog.vue'
import PersonForm from './components/PersonForm.vue'
import CertForm from './components/CertForm.vue'
import PlanDialog from './components/PlanDialog.vue'
import ImportDialog from './components/ImportDialog.vue'
import MappingDialog from './components/MappingDialog.vue'
import ImagePreview from './components/ImagePreview.vue'
import TypesDialog from './components/TypesDialog.vue'
import { isTauri } from './api/client'
import { dlgCurrent, dlgDone } from './api/panes'
import { applyTheme, cachedTheme } from './lib/theme'

const kind = ref('')
const data = ref<Record<string, any>>({})
const width = ref(520)
/** 每弹一次加一，用来强制重建内容：同一个弹窗第二次打开时状态是干净的，autofocus 也会重新生效 */
const seq = ref(0)

/** 浏览器里跑时从地址栏取内容，方便单独看某个弹窗 */
const query = new URLSearchParams(location.search)

const isPreview = computed(() => kind.value === 'preview')

async function load() {
  if (!isTauri()) {
    kind.value = query.get('kind') ?? 'confirm'
    try {
      data.value = JSON.parse(query.get('payload') ?? '{}')
    } catch {
      data.value = {}
    }
    width.value = Number(query.get('w') ?? 0) || 520
    await fit()
    return
  }
  const cur = await dlgCurrent()
  if (!cur) return
  kind.value = cur.kind
  try {
    data.value = JSON.parse(cur.payload || '{}')
  } catch {
    data.value = {}
  }
  width.value = cur.width || 520
  seq.value += 1
  await fit()
}

/** 量内容 → 把窗口收到刚好装得下 */
async function fit() {
  if (!isTauri() || isPreview.value) return
  await nextTick()
  await new Promise((r) => requestAnimationFrame(() => r(null)))
  const shell = document.querySelector('.wshell') as HTMLElement | null
  if (!shell) return

  // 注意不能量 .wshell（它撑满窗口，量出来永远是窗口高），要量里面真正的内容
  const header = (shell.querySelector(':scope > header') as HTMLElement | null)?.offsetHeight ?? 44
  const footer = (shell.querySelector(':scope > footer') as HTMLElement | null)?.offsetHeight ?? 0
  const body = shell.querySelector(':scope > .wbody') as HTMLElement | null
  let content = 0
  if (body) {
    for (const el of Array.from(body.children)) content += (el as HTMLElement).offsetHeight
  }

  const pad = 2 * parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--pad') || '16')
  const maxH = (window.screen?.availHeight ?? 1000) - 90
  const h = Math.min(Math.ceil(header + footer + content + pad + 2), maxH)
  try {
    await getCurrentWindow().setSize(new LogicalSize(width.value, h))
  } catch {
    /* 设不了就按原来的尺寸待着 */
  }
}

/** 收工：告诉主窗结果，自己收起来 */
async function done(result: unknown) {
  if (isTauri()) {
    await dlgDone(JSON.stringify(result ?? { cancelled: true })).catch(() => {})
  } else {
    window.close()
  }
}

const cancel = () => done({ cancelled: true })

let unOpen: (() => void) | undefined
let unTheme: (() => void) | undefined

onMounted(async () => {
  applyTheme(cachedTheme())
  await load()
  if (!isTauri()) return
  unOpen = await listen('dlg-open', () => void load())
  // 主窗换了配色，对话框跟着换，不然两边颜色不一样
  unTheme = await listen<{ theme?: string }>('settings-changed', (e) => {
    if (e.payload?.theme) applyTheme(e.payload.theme)
  })
})

onUnmounted(() => {
  unOpen?.()
  unTheme?.()
})
</script>

<template>
  <div :key="seq" class="host">
    <ConfirmDialog
      v-if="kind === 'confirm'"
      :title="data.title ?? '确认'"
      :lines="data.lines ?? []"
      :confirm-text="data.confirmText"
      :danger="data.danger"
      @ok="done({ ok: true })"
      @close="cancel"
    />

    <ChoiceDialog
      v-else-if="kind === 'choice'"
      :title="data.title ?? '请选择'"
      :lines="data.lines ?? []"
      :choices="data.choices ?? []"
      @pick="done({ key: $event })"
      @close="cancel"
    />

    <PersonForm
      v-else-if="kind === 'person'"
      :mode="data.mode ?? 'create'"
      :person="data.person ?? null"
      @submit="done($event)"
      @close="cancel"
    />

    <CertForm
      v-else-if="kind === 'cert' && data.person"
      :mode="data.mode ?? 'add'"
      :person="data.person"
      :cert="data.cert ?? null"
      @submit="done($event)"
      @close="cancel"
    />

    <PlanDialog
      v-else-if="kind === 'plan'"
      :items="data.items ?? []"
      @apply="done({ items: $event })"
      @close="cancel"
    />

    <ImportDialog
      v-else-if="kind === 'import'"
      :rows="data.rows ?? []"
      @create="done({ rows: $event })"
      @close="cancel"
    />

    <MappingDialog
      v-else-if="kind === 'mapping'"
      :initial="data.initial ?? null"
      :types="data.types ?? []"
      @save="done({ rule: $event })"
      @close="cancel"
    />

    <TypesDialog
      v-else-if="kind === 'types'"
      :root="data.root ?? ''"
      :types="data.types ?? []"
      :discovered="data.discovered ?? []"
      @save="done({ types: $event })"
      @close="cancel"
    />

    <ImagePreview v-else-if="kind === 'preview'" :cert="data.cert" @close="cancel" />
  </div>
</template>

<style scoped>
.host {
  display: flex;
  flex-direction: column;
}
</style>
