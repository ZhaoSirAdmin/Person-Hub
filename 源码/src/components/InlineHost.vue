<script setup lang="ts">
/**
 * 页面内提示 / 输入框 / 确认框的宿主：主窗口和两个工具小窗各挂一个（见 lib/inline.ts）。
 * Esc / 点遮罩 = 取消；输入框里回车 = 确定。有框开着时 Esc 在捕获阶段吃掉，
 * 免得小窗那边以为是「关闭小窗」。
 */
import { nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import Icon from './Icon.vue'
import { inline, resolveConfirm, resolvePrompt } from '../lib/inline'

const inputEl = ref<HTMLInputElement | null>(null)

watch(
  () => inline.prompt,
  async (p) => {
    if (!p) return
    await nextTick()
    inputEl.value?.focus()
    inputEl.value?.select()
  }
)

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  if (inline.prompt) {
    e.preventDefault()
    e.stopPropagation()
    resolvePrompt(null)
  } else if (inline.confirm) {
    e.preventDefault()
    e.stopPropagation()
    resolveConfirm(false)
  }
}

onMounted(() => window.addEventListener('keydown', onKey, true))
onUnmounted(() => window.removeEventListener('keydown', onKey, true))

function submitPrompt() {
  resolvePrompt(inline.prompt?.value ?? '')
}
</script>

<template>
  <!-- 提示条 -->
  <Transition name="itip">
    <div v-if="inline.tip" class="itip" :class="inline.tip.kind" role="status">
      <b>{{ inline.tip.title }}</b>
      <span v-if="inline.tip.text">{{ inline.tip.text }}</span>
    </div>
  </Transition>

  <!-- 输入框 -->
  <div v-if="inline.prompt" class="mask" @mousedown.self="resolvePrompt(null)">
    <div class="card">
      <h3>{{ inline.prompt.title }}</h3>
      <p v-if="inline.prompt.message" class="msg">{{ inline.prompt.message }}</p>
      <input
        ref="inputEl"
        v-model="inline.prompt.value"
        class="inp"
        spellcheck="false"
        @keydown.enter.prevent="submitPrompt"
      />
      <div class="acts">
        <button class="btn btn-sm" @click="resolvePrompt(null)">取消</button>
        <button class="btn btn-sm btn-primary" @click="submitPrompt">确定</button>
      </div>
    </div>
  </div>

  <!-- 确认框 -->
  <div v-if="inline.confirm" class="mask" @mousedown.self="resolveConfirm(false)">
    <div class="card">
      <h3>{{ inline.confirm.title }}</h3>
      <p class="msg">{{ inline.confirm.message }}</p>
      <div class="acts">
        <button class="btn btn-sm" @click="resolveConfirm(false)">取消</button>
        <button class="btn btn-sm btn-primary" @click="resolveConfirm(true)">
          <Icon name="check" :size="12" />确定
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.itip {
  position: fixed;
  left: 50%;
  bottom: 26px;
  z-index: 9000;
  transform: translateX(-50%);
  max-width: min(520px, calc(100vw - 32px));
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 9px 14px;
  border-radius: var(--radius-box);
  border: 1px solid var(--border-hi);
  background: var(--panel);
  box-shadow: 0 10px 30px rgba(0, 0, 0, 0.28);
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: 1.55;
  white-space: pre-wrap;
  pointer-events: none;
}
.itip b {
  font-size: var(--fs-sm);
  font-weight: 600;
}
.itip.ok {
  border-color: color-mix(in srgb, var(--ok, #3fae72) 55%, var(--border));
}
.itip.ok b {
  color: var(--ok, #3fae72);
}
.itip.warn {
  border-color: color-mix(in srgb, var(--warn, #d9962f) 55%, var(--border));
}
.itip.warn b {
  color: var(--warn, #d9962f);
}
.itip.error {
  border-color: color-mix(in srgb, var(--danger, #e06565) 55%, var(--border));
}
.itip.error b {
  color: var(--danger, #e06565);
}
.itip-enter-active,
.itip-leave-active {
  transition: opacity 0.16s, transform 0.16s;
}
.itip-enter-from,
.itip-leave-to {
  opacity: 0;
  transform: translate(-50%, 6px);
}

.mask {
  position: fixed;
  inset: 0;
  z-index: 9500;
  display: grid;
  place-items: center;
  padding: 20px;
  background: rgba(0, 0, 0, 0.42);
}
.card {
  width: min(400px, 100%);
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 16px;
  border-radius: var(--radius-window, 10px);
  border: 1px solid var(--window-border, var(--border));
  background: var(--window-layer, var(--panel));
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.35);
}
.card h3 {
  margin: 0;
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
}
.msg {
  margin: 0;
  font-size: var(--fs-sm);
  line-height: 1.65;
  color: var(--text-sub);
  white-space: pre-wrap;
  word-break: break-word;
}
.inp {
  height: var(--ctl-h);
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-ctl);
  background: var(--field);
  color: var(--text);
  font-size: var(--fs);
  outline: none;
}
.inp:focus {
  border-color: var(--accent);
}
.acts {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 2px;
}
</style>
