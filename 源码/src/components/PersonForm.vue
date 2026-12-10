<script setup lang="ts">
import { computed, ref } from 'vue'
import Modal from './Modal.vue'
import Icon from './Icon.vue'
import type { Person } from '../types'
import { idCardAge, idCardBirthday, idCardGender, idCardValid } from '../lib/format'

const props = defineProps<{ mode: 'create' | 'edit'; person?: Person | null }>()
const emit = defineEmits<{ close: []; submit: [{ name: string; idCard: string }] }>()

const name = ref(props.person?.name ?? '')
const idCard = ref(props.person?.idCard ?? '')
const touched = ref(false)

const cleanName = computed(() => name.value.trim())
const cleanId = computed(() => idCard.value.trim().toUpperCase())

const nameErr = computed(() => (cleanName.value ? '' : '姓名不能为空'))
const idErr = computed(() => {
  const s = cleanId.value
  if (!s) return '身份证号不能为空'
  if (s.length !== 15 && s.length !== 18) return `现在是 ${s.length} 位，应为 15 位或 18 位`
  if (!idCardValid(s)) return '校验位不对，请再核对一遍'
  return ''
})
const valid = computed(() => !nameErr.value && !idErr.value)

const dirPreview = computed(() => `${cleanName.value || '姓名'}+${cleanId.value || '身份证号'}`)
const changed = computed(() => {
  if (props.mode === 'create') return true
  return props.person?.name !== cleanName.value || props.person?.idCard !== cleanId.value
})

function submit() {
  touched.value = true
  if (!valid.value || !changed.value) return
  emit('submit', { name: cleanName.value, idCard: cleanId.value })
}
</script>

<template>
  <Modal
    :title="mode === 'create' ? '新增人员' : '编辑人员'"
    @close="emit('close')"
  >
    <div class="form">
      <div>
        <label class="field-label">姓名</label>
        <input
          v-model="name"
          class="input"
          :class="{ 'is-bad': touched && nameErr }"
          placeholder="与身份证一致"
          autofocus
          @keydown.enter="submit"
        />
        <p v-if="touched && nameErr" class="hint is-bad">{{ nameErr }}</p>
      </div>

      <div>
        <label class="field-label">身份证号</label>
        <input
          v-model="idCard"
          class="input mono"
          :class="{ 'is-bad': touched && idErr }"
          placeholder="18 位（末位可为 X）"
          maxlength="18"
          @keydown.enter="submit"
        />
        <p v-if="touched && idErr" class="hint is-bad">{{ idErr }}</p>
        <p v-else-if="!idErr" class="hint">
          {{ idCardBirthday(cleanId) }} · {{ idCardGender(cleanId) }} · {{ idCardAge(cleanId) }}
        </p>
        <p v-else class="hint">系统会核对校验位，不是随便 18 位都能过</p>
      </div>

      <div class="preview">
        <span class="k">将使用文件夹名</span>
        <code class="mono ellipsis" :title="dirPreview">{{ dirPreview }}</code>
      </div>

      <div v-if="mode === 'edit'" class="notice">
        <Icon name="alert" :size="13" />
        <span>
          改姓名或身份证号会把文件夹和里面
          <b>{{ person?.certs.length ?? 0 }}</b>
          个证件的前缀一起改掉，不是只改显示。
        </span>
      </div>
      <div v-else class="notice">
        <Icon name="info" :size="13" />
        <span>只建文件夹，证件添加后自动按「姓名+身份证号-类型」命名。</span>
      </div>
    </div>

    <template #footer>
      <button class="btn" @click="emit('close')">取消</button>
      <button class="btn btn-primary" :disabled="!valid || !changed" @click="submit">
        {{ mode === 'create' ? '创建' : '保存' }}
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
.notice b {
  color: var(--text);
}
</style>
