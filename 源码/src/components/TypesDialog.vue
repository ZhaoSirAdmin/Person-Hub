<script setup lang="ts">
/**
 * 证件类型管理（原来是「生成证件」面板里的一段，现在单独开一个窗口）。
 *
 * 规矩：这个窗口里改的只是内存里的一份清单，点「保存」才落盘。
 * 导出/导入/恢复基准也一样 —— 导进来只是换掉清单，不写文件，
 * 免得点了取消、磁盘却已经被改过。
 */
import { reactive, ref } from 'vue'
import Modal from './Modal.vue'
import Icon from './Icon.vue'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import { errText, isTauri } from '../api/client'
import { baseTypes, exportTypes, parseTypes } from '../api/cardgen'
import type { CertType } from '../types'

const props = defineProps<{
  root: string
  types: CertType[]
  discovered: CertType[]
}>()
const emit = defineEmits<{ close: []; save: [CertType[]] }>()

/** 工作副本：不动父组件那份 */
const list = ref<CertType[]>(props.types.map((t) => ({ ...t })))
const newType = reactive({ name: '' })
const note = ref('')

function say(msg: string) {
  note.value = msg
  window.setTimeout(() => {
    if (note.value === msg) note.value = ''
  }, 3600)
}

function addType() {
  const name = newType.name.trim()
  if (!name) return
  if (list.value.some((t) => t.name === name)) {
    say('这个类型已经有了')
    return
  }
  list.value = [...list.value, { name }]
  newType.name = ''
}

function removeType(name: string) {
  list.value = list.value.filter((t) => t.name !== name)
}

/** 名单里有、清单里没有的类型，一键补进来（还没存，点保存才生效） */
function addDiscovered() {
  const known = new Set(list.value.map((t) => t.name))
  const add = props.discovered.filter((t) => !known.has(t.name))
  if (!add.length) return
  list.value = [...list.value, ...add.map((t) => ({ ...t }))]
  say(`补入 ${add.length} 个类型，点保存生效`)
}

async function restoreBase() {
  try {
    const base = await baseTypes()
    list.value = base.map((t) => ({ ...t }))
    say(`已换回 card.txt 基准（${base.length} 项），点保存生效`)
  } catch (e) {
    say(errText(e))
  }
}

async function pickSave(): Promise<string | null> {
  if (!isTauri()) return 'D:\\示例数据\\证件类型.xlsx'
  const p = await saveDialog({
    defaultPath: '证件类型.xlsx',
    filters: [{ name: 'Excel 表格', extensions: ['xlsx'] }],
  })
  return typeof p === 'string' ? p : null
}

async function pickXlsx(): Promise<string | null> {
  if (!isTauri()) return 'D:\\示例数据\\证件类型.xlsx'
  const p = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: 'Excel 表格', extensions: ['xlsx', 'xls'] }],
  })
  return typeof p === 'string' ? p : null
}

async function doExport() {
  const p = await pickSave()
  if (!p) return
  try {
    const n = await exportTypes(p, list.value)
    say(`已导出 ${n} 条`)
  } catch (e) {
    say(errText(e))
  }
}

async function doImport() {
  const p = await pickXlsx()
  if (!p) return
  try {
    const rows = await parseTypes(p)
    list.value = rows.map((t) => ({ ...t }))
    say(`读入 ${rows.length} 条，点保存生效`)
  } catch (e) {
    say(errText(e))
  }
}

function save() {
  emit('save', list.value)
}
</script>

<template>
  <Modal title="证件类型管理" @close="emit('close')">
    <div class="tmanage">
      <p class="hint">
        基准是 card.txt 的 43 项。名单里出现、清单里没有的类型不会自动加进来，下面可以一键补。
      </p>

      <div v-if="discovered.length" class="badge-row">
        <button class="btn btn-sm" @click="addDiscovered">
          <Icon name="plus" :size="13" />补入名单里的 {{ discovered.length }} 个类型
        </button>
      </div>

      <div class="addrow">
        <input
          v-model="newType.name"
          class="input"
          placeholder="新类型名，如：保安员证+资格证"
          @keydown.enter.prevent="addType"
        />
        <button class="btn btn-sm" :disabled="!newType.name.trim()" @click="addType">添加</button>
      </div>

      <div class="tlist">
        <div v-for="(t, i) in list" :key="i" class="titem">
          <input v-model="t.name" class="input" />
          <button class="icon-btn is-danger" title="删除" @click="removeType(t.name)">
            <Icon name="trash" :size="13" />
          </button>
        </div>
        <p v-if="!list.length" class="hint">清单是空的，点「恢复基准」拿回 43 项</p>
      </div>

      <p v-if="note" class="hint is-ok-line">{{ note }}</p>
    </div>

    <template #footer>
      <button class="btn btn-sm" @click="doExport">
        <Icon name="download" :size="13" />导出 Excel
      </button>
      <button class="btn btn-sm" @click="doImport">
        <Icon name="upload" :size="13" />导入 Excel
      </button>
      <button class="btn btn-sm btn-ghost" title="丢弃当前清单，回到 card.txt 的 43 项" @click="restoreBase">
        恢复基准
      </button>
      <div class="grow" />
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" @click="save">保存</button>
    </template>
  </Modal>
</template>

<style scoped>
.tmanage {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.hint {
  line-height: 1.6;
}
.badge-row {
  display: flex;
  gap: 8px;
}
.addrow {
  display: flex;
  gap: 8px;
}
.addrow .input {
  flex: 1;
}
.tlist {
  display: flex;
  flex-direction: column;
  gap: 6px;
  /* 固定高度：窗口按内容收，写 vh 会自己追自己 */
  max-height: 440px;
  overflow-y: auto;
  padding-right: 2px;
}
.titem {
  display: flex;
  gap: 8px;
  align-items: center;
}
.titem .input {
  flex: 1;
}
.is-ok-line {
  color: var(--ok);
}
.grow {
  flex: 1;
}
</style>
