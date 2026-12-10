<script setup lang="ts">
import { computed, reactive } from 'vue'
import Modal from './Modal.vue'
import type { CertType, MappingRule } from '../types'

const props = defineProps<{
  initial?: MappingRule | null
  types: CertType[]
}>()
const emit = defineEmits<{ close: []; save: [MappingRule] }>()

type Draft = { fromList: string[]; texts: string[]; layout: 'row' | 'column' }

/* 局部草稿：点确定才回传给父组件 */
const d = reactive<Draft>({
  fromList: parse(props.initial?.from ?? ''),
  texts: parse(props.initial?.fromText ?? ''),
  layout: props.initial?.layout === 'row' ? 'row' : 'column',
})

function parse(raw: string): string[] {
  return raw
    .replace(/，/g, ',')
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean)
}

const filling = reactive({ name: '', query: '', manual: '' })

const allNames = computed(() => {
  const set = new Set(props.types.map((t) => t.name))
  d.fromList.forEach((t) => set.add(t))
  return [...set]
})
const shown = computed(() =>
  allNames.value.filter((t) => !filling.query.trim() || t.includes(filling.query.trim()))
)

function toggle(t: string) {
  const i = d.fromList.indexOf(t)
  if (i >= 0) {
    d.fromList.splice(i, 1)
    d.texts.splice(i, 1)
  } else {
    d.fromList.push(t)
    d.texts.push('')
  }
}

function fillAll() {
  const v = filling.name.trim()
  if (!v) return
  d.texts = d.fromList.map(() => v)
}

function addManual() {
  const v = filling.manual.trim()
  if (!v) return
  if (!d.fromList.includes(v)) {
    d.fromList.push(v)
    d.texts.push('')
  }
  filling.manual = ''
}

const missingCount = computed(
  () => d.fromList.filter((_, i) => !(d.texts[i] ?? '').trim()).length
)
const valid = computed(() => d.fromList.length > 0 && missingCount.value === 0)

function save() {
  if (!valid.value) return
  emit('save', {
    from: d.fromList.join(', '),
    fromText: d.fromList.map((_, i) => (d.texts[i] ?? '').trim()).join(', '),
    layout: d.layout,
  })
}
</script>

<template>
  <Modal :title="initial ? '编辑映射' : '添加映射'" @close="emit('close')">
    <div class="form">
      <div>
        <label class="field-label">要合并的原始证件类型</label>
        <div class="picked">
          <span v-for="t in d.fromList" :key="t" class="chip is-info">
            {{ t }}
            <button class="x" title="移除" @click="toggle(t)">×</button>
          </span>
          <span v-if="!d.fromList.length" class="hint">还没选，从下面勾</span>
        </div>
      </div>

      <div class="pool">
        <input v-model="filling.query" class="input" placeholder="搜索证件类型…" />
        <div class="pool-list">
          <button
            v-for="t in shown"
            :key="t"
            class="pick"
            :class="{ on: d.fromList.includes(t) }"
            @click="toggle(t)"
          >
            {{ t }}
          </button>
          <span v-if="!shown.length" class="hint">清单里没有匹配项，可在下面手动加</span>
        </div>
        <div class="manual">
          <input
            v-model="filling.manual"
            class="input"
            placeholder="手动加一个类型（清单里没有的）"
            @keydown.enter.prevent="addManual"
          />
          <button class="btn btn-sm" :disabled="!filling.manual.trim()" @click="addManual">
            添加
          </button>
        </div>
      </div>

      <div>
        <label class="field-label">文档里显示成什么名字</label>
        <div v-if="!d.fromList.length" class="hint">勾选类型后，这里逐个出现。</div>
        <template v-else>
          <div class="manual">
            <input
              v-model="filling.name"
              class="input"
              placeholder="统一填一个名字（可选），如：身份证"
              @keydown.enter.prevent="fillAll"
            />
            <button class="btn btn-sm" :disabled="!filling.name.trim()" @click="fillAll">
              全部填入
            </button>
          </div>
          <div class="rows">
            <div v-for="(t, i) in d.fromList" :key="t + i" class="row">
              <span class="from ellipsis" :title="t">{{ t }}</span>
              <span class="arrow">→</span>
              <input v-model="d.texts[i]" class="input" placeholder="显示名称" />
            </div>
          </div>
        </template>
      </div>

      <div>
        <label class="field-label">这几张图在文档里怎么排</label>
        <div class="layout">
          <button
            class="opt"
            :class="{ on: d.layout === 'row' }"
            @click="d.layout = 'row'"
          >
            <b>横向</b><span>并排一行（适合正反面、多页证明）</span>
          </button>
          <button
            class="opt"
            :class="{ on: d.layout === 'column' }"
            @click="d.layout = 'column'"
          >
            <b>纵向</b><span>上下排列（适合同类型多张）</span>
          </button>
        </div>
      </div>

      <p v-if="missingCount" class="hint is-bad">还有 {{ missingCount }} 个类型没填显示名</p>
    </div>

    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" :disabled="!valid" @click="save">保存映射</button>
    </template>
  </Modal>
</template>

<style scoped>
.form {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.picked {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  min-height: 24px;
}
.x {
  border: 0;
  background: none;
  color: inherit;
  cursor: pointer;
  padding: 0 1px;
  opacity: 0.7;
}
.x:hover {
  opacity: 1;
}
.pool {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-box);
}
.pool-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  max-height: 116px;
  overflow-y: auto;
}
.pick {
  border: 1px solid var(--border);
  background: transparent;
  color: var(--text-sub);
  border-radius: var(--radius-mini);
  padding: 3px 8px;
  font-size: var(--fs-sm);
  cursor: pointer;
}
.pick:hover {
  border-color: var(--border-hi);
  color: var(--text);
}
.pick.on {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  color: var(--text);
}
.manual {
  display: flex;
  gap: 8px;
}
.manual .input {
  flex: 1;
}
.rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 8px;
}
.row {
  display: flex;
  align-items: center;
  gap: 8px;
}
.from {
  width: 170px;
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.arrow {
  color: var(--text-dim);
  flex: none;
}
.layout {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}
.opt {
  display: flex;
  flex-direction: column;
  gap: 2px;
  align-items: flex-start;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  cursor: pointer;
  text-align: left;
}
.opt:hover {
  border-color: var(--border-hi);
}
.opt.on {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.opt b {
  font-size: var(--fs);
  color: var(--text);
}
.opt span {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
</style>
