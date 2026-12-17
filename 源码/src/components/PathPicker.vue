<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import Icon from './Icon.vue'
import { isTauri } from '../api/client'
import { checkPath } from '../api/sys'
import { classifyDrop, dirOf } from '../lib/drop'

const props = withDefaults(
  defineProps<{
    modelValue: string
    kind?: 'dir' | 'file'
    exts?: string[]
    placeholder?: string
    hint?: string
    compact?: boolean
    /** 允许把一堆文件拖进来：拖到文件时 emit files，值取它所在目录 */
    acceptFiles?: boolean
  }>(),
  { kind: 'dir', placeholder: '把文件夹拖进来，或点「选择…」', compact: false }
)
const emit = defineEmits<{
  'update:modelValue': [string]
  picked: [string]
  /** 拖进来的文件（acceptFiles 时才有） */
  files: [string[]]
}>()

const dragging = ref(false)
const rootEl = ref<HTMLElement | null>(null)
const baseName = computed(() => {
  const parts = props.modelValue.split(/[\\/]/).filter(Boolean)
  return parts.length ? parts[parts.length - 1] : ''
})
const err = ref('')
let un: (() => void) | undefined

/**
 * 落点是不是落在我身上。
 *
 * 拖放事件是**整个窗口共用的**：一个窗口里挂几个 PathPicker，就会有几个监听同时收到同一次 drop。
 * 以前没做命中判断，结果在「材料归位」里拖一次散图目录，侧栏的「名单目录」也跟着被改了
 * （而且还会存进 settings.json）。所以按落点坐标做一次命中判断，只让被拖到的那个接。
 */
function hit(pos?: { x: number; y: number }): boolean {
  if (!pos || !rootEl.value) return false
  const dpr = window.devicePixelRatio || 1
  const el = document.elementFromPoint(pos.x / dpr, pos.y / dpr)
  return !!el && rootEl.value.contains(el)
}

async function accept(path: string) {
  const r = await checkPath(path).catch(() => null)
  if (!r || !r.exists) {
    err.value = '路径不存在'
    return
  }
  if (props.kind === 'dir' && !r.isDir && !props.acceptFiles) {
    err.value = '这里要选文件夹'
    return
  }
  if (props.acceptFiles && !r.isDir) {
    err.value = ''
    // 先 picked 再 files：主界面的 onSrc 会把 srcFiles 清空，顺序反了「只处理这几张」就没了
    emit('update:modelValue', dirOf(path))
    emit('picked', dirOf(path))
    emit('files', [path])
    return
  }
  if (props.kind === 'file' && r.isDir) {
    err.value = '这里要选文件'
    return
  }
  if (props.kind === 'file' && props.exts?.length) {
    const ok = props.exts.some((e) => path.toLowerCase().endsWith(e))
    if (!ok) {
      err.value = `只接受 ${props.exts.join(' / ')}`
      return
    }
  }
  err.value = ''
  emit('update:modelValue', path)
  emit('picked', path)
}

async function pick() {
  if (!isTauri()) {
    const demo = props.kind === 'dir' ? 'D:\\示例数据\\名单' : 'D:\\示例数据\\名单.xlsx'
    void accept(demo)
    return
  }
  const p = await open({
    multiple: false,
    directory: props.kind === 'dir',
    filters: props.exts?.length ? [{ name: '文件', extensions: props.exts }] : undefined,
  })
  if (typeof p === 'string') void accept(p)
}

onMounted(async () => {
  if (!isTauri()) return
  try {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview')
    un = await getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload
      if (p.type === 'over' || p.type === 'enter') {
        dragging.value = hit(p.position)
        return
      }
      if (p.type === 'leave') {
        dragging.value = false
        return
      }
      if (p.type === 'drop') {
        dragging.value = false
        // 拖到别处（比如「材料归位」的输入框）就别插手
        if (!hit(p.position)) return
        const paths = p.paths ?? []
        if (!paths.length) return
        void handleDrop(paths)
      }
    })
  } catch {
    // 浏览器预览里没有拖放事件，不提示
  }
})

/**
 * 松手：可能是文件夹，也可能是一堆散图（acceptFiles 时两种都收）。
 *
 * 以前靠「路径末尾有没有 / 或 \」判断是不是目录，但 Tauri 拖放给的目录路径**不带**尾斜杠，
 * 结果文件夹被当成文件 → 取成它的上一级目录（拖 D:\Desktop\2026-12-14 09-26-51 变成 D:\Desktop）。
 * 现在挨个问后端确认类型，目录就用目录自己的路径。
 */
async function handleDrop(paths: string[]) {
  if (props.acceptFiles) {
    const { dirs, files } = await classifyDrop(paths)
    // 只拖了散图：按「只处理这几张」走，源目录取它们所在的文件夹
    if (files.length && !dirs.length) {
      err.value = ''
      // 先 picked 再 files（见 accept 里的说明）
      emit('update:modelValue', dirOf(files[0]))
      emit('picked', dirOf(files[0]))
      emit('files', files)
      return
    }
    // 拖的是文件夹（夹带文件也以文件夹为准）：用文件夹自己的路径
    if (dirs.length) {
      err.value = dirs.length > 1 ? `已忽略其余 ${dirs.length - 1} 个` : ''
      void accept(dirs[0])
      return
    }
  }
  if (paths.length > 1) err.value = `已忽略其余 ${paths.length - 1} 个`
  void accept(paths[0])
}
onUnmounted(() => un?.())
</script>

<template>
  <div ref="rootEl" class="pp" :class="{ hot: dragging, bad: !!err, compact }">
    <button v-if="compact" class="pick" :title="modelValue || placeholder" @click="pick">
      <span class="ico"><Icon name="folder" :size="14" /></span>
      <span class="name ellipsis">{{ baseName || '选择名单目录' }}</span>
      <Icon name="search" :size="13" class="pickend" />
    </button>
    <div v-else class="row">
      <span class="ico"><Icon :name="kind === 'dir' ? 'folder' : 'file'" :size="14" /></span>
      <input
        class="input path"
        :value="modelValue"
        readonly
        :placeholder="placeholder"
        :title="modelValue"
      />
      <button class="btn btn-sm" @click="pick">
        <Icon name="search" :size="13" />选择…
      </button>
    </div>
    <p v-if="err" class="hint is-bad">{{ err }}</p>
    <p v-else-if="dragging" class="hint">松手就用这个路径</p>
    <p v-else-if="hint" class="hint">{{ hint }}</p>
  </div>
</template>

<style scoped>
.pp {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.pick {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  height: var(--ctl-h);
  padding: 0 9px;
  border-radius: var(--radius-ctl);
  border: 1px dashed var(--border-hi);
  background: var(--field);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  cursor: pointer;
  min-width: 0;
  text-align: left;
}
.pick:hover {
  border-color: var(--accent);
  color: var(--text);
}
.pick .name {
  flex: 1;
  min-width: 0;
}
.pickend {
  flex: none;
  color: var(--text-dim);
}
.pp.hot .pick {
  border-color: var(--accent);
  border-style: solid;
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}

.row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px;
  border: 1px dashed transparent;
  border-radius: var(--radius-box);
  transition: border-color 0.14s, background 0.14s;
}
.pp.hot .row {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}
.pp.bad .row {
  border-color: color-mix(in srgb, var(--danger) 55%, transparent);
}
.ico {
  color: var(--text-dim);
  display: grid;
  place-items: center;
  flex: none;
}
.path {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text-sub);
  text-overflow: ellipsis;
}
.hint {
  padding-left: 4px;
}
</style>
