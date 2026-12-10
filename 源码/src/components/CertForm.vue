<script setup lang="ts">
import { computed, ref } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import Modal from './Modal.vue'
import Icon from './Icon.vue'
import type { Cert, Person } from '../types'
import { isTauri } from '../api/client'

const props = defineProps<{
  mode: 'add' | 'rename' | 'replace'
  person: Person
  cert?: Cert | null
}>()
const emit = defineEmits<{
  close: []
  submit: [{ certType: string; srcPath: string }]
}>()

const COMMON = [
  '身份证正面',
  '身份证背面',
  '保安员证+资格证',
  '保安员证+等级证',
  '劳动合同1',
  '劳动合同2',
  '无犯罪证明记录',
  '电子预防接种证',
  '消防设施操作员1',
  '消防设施操作员2',
  '退伍证',
  '学历',
  '社保',
  '驾驶证',
  '本人照片',
  '安检培训合格证',
]

const certType = ref(props.cert?.certType ?? '')
const srcPath = ref('')
const touched = ref(false)

const typeErr = computed(() => {
  const t = certType.value.trim()
  if (!t) return '类型不能为空'
  if (/[\\/:*?"<>|+\-]/.test(t)) return '不能包含 \\ / : * ? " < > | + -'
  if (t.length > 40) return '太长了'
  return ''
})
const fileErr = computed(() => (props.mode === 'replace' || props.mode === 'add' ? (srcPath.value ? '' : '请选择一张图片') : ''))
const valid = computed(() => (props.mode === 'replace' ? !fileErr.value : !typeErr.value && !fileErr.value))

const fileName = computed(() => srcPath.value.split(/[\\/]/).pop() ?? '')

async function pickFile() {
  if (!isTauri()) {
    srcPath.value = 'D:\\示例数据\\图片\\扫描件.png'
    return
  }
  const p = await open({
    multiple: false,
    directory: false,
    filters: [{ name: '图片', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }],
  })
  if (typeof p === 'string') srcPath.value = p
}

function submit() {
  touched.value = true
  if (!valid.value) return
  emit('submit', { certType: certType.value.trim(), srcPath: srcPath.value })
}

const title = computed(() =>
  props.mode === 'add' ? '添加证件' : props.mode === 'rename' ? '改证件类型' : '换一张图'
)
</script>

<template>
  <Modal :title="title" @close="emit('close')">
    <div class="form">
      <div v-if="mode === 'replace'" class="target">
        <span class="k">替换</span>
        <span class="v mono ellipsis">{{ cert?.fileName }}</span>
      </div>

      <div v-if="mode !== 'replace'">
        <label class="field-label">证件类型</label>
        <input
          v-model="certType"
          class="input"
          :class="{ 'is-bad': touched && typeErr }"
          placeholder="如：身份证正面、劳动合同1"
          @keydown.enter="submit"
        />
        <div class="chips">
          <button
            v-for="t in COMMON"
            :key="t"
            class="chip pick"
            :class="{ on: certType.trim() === t }"
            @click="certType = t"
          >
            {{ t }}
          </button>
        </div>
        <p v-if="touched && typeErr" class="hint is-bad">{{ typeErr }}</p>
        <p v-else class="hint">类型里的「-」是分隔符、「+」是人员分隔符，都不许用</p>
      </div>

      <div v-if="mode !== 'rename'">
        <label class="field-label">图片文件</label>
        <div class="filerow">
          <div class="filebox" :class="{ bad: touched && fileErr }">
            <Icon name="image" :size="14" />
            <span class="ellipsis" :title="srcPath">{{ fileName || '还没选' }}</span>
          </div>
          <button class="btn btn-sm" @click="pickFile">选择图片…</button>
        </div>
        <p v-if="touched && fileErr" class="hint is-bad">{{ fileErr }}</p>
        <p v-else class="hint">png / jpg / jpeg / webp / bmp</p>
      </div>

      <div v-if="mode !== 'replace'" class="preview">
        <span class="k">存成</span>
        <code class="mono ellipsis">
          {{ person.dirName }}-{{ certType.trim() || '类型' }}.png
        </code>
      </div>

      <div v-if="mode === 'replace'" class="notice">
        <Icon name="alert" :size="13" />
        <span>旧图会移入系统回收站，不是直接删掉。</span>
      </div>
    </div>

    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" :disabled="!valid" @click="submit">
        {{ mode === 'add' ? '添加' : mode === 'rename' ? '改名' : '替换' }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.form {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  margin-top: 8px;
  max-height: 92px;
  overflow-y: auto;
}
.pick {
  cursor: pointer;
  height: 22px;
}
.pick:hover {
  color: var(--text);
  border-color: var(--border-hi);
}
.pick.on {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 26%, transparent);
  border-color: var(--accent);
}
.filerow {
  display: flex;
  gap: 8px;
  align-items: center;
}
.filebox {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text-sub);
  font-size: var(--fs-sm);
}
.filebox.bad {
  border-color: var(--danger);
}
.preview {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-ctl);
  background: var(--field);
  border: 1px solid var(--border);
  min-width: 0;
}
.preview .k {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.preview code {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  min-width: 0;
}
.target {
  display: flex;
  gap: 8px;
  align-items: center;
  padding: 8px 10px;
  border-radius: var(--radius-ctl);
  background: var(--field);
  border: 1px solid var(--border);
}
.target .k {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.target .v {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  min-width: 0;
}
.notice {
  display: flex;
  gap: 7px;
  align-items: flex-start;
  padding: 8px 10px;
  border-radius: var(--radius-ctl);
  border: 1px solid color-mix(in srgb, var(--warn) 32%, var(--border));
  background: color-mix(in srgb, var(--warn) 8%, transparent);
  color: var(--text-sub);
  font-size: var(--fs-sm);
  line-height: 1.65;
}
.notice svg {
  color: var(--warn);
  margin-top: 3px;
  flex: none;
}
</style>
