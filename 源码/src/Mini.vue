<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import Icon from './components/Icon.vue'
import { errText, isTauri } from './api/client'
import { miniHide, pressCombo, typePersonName } from './api/sys'
import { safeWin } from './lib/win'

const win = safeWin()
const name = ref('')
const hint = ref('')
const busy = ref(false)

let un: (() => void) | undefined

// 小窗也能拖（无边框标题条）
let armed = false
let sx = 0
let sy = 0
function onDown(e: MouseEvent) {
  if (e.button !== 0) return
  if ((e.target as HTMLElement)?.closest('button')) return
  armed = true
  sx = e.clientX
  sy = e.clientY
}
function onMove(e: MouseEvent) {
  if (!armed) return
  if (Math.abs(e.clientX - sx) > 4 || Math.abs(e.clientY - sy) > 4) {
    armed = false
    win?.startDragging().catch(() => {})
  }
}
function onUp() {
  armed = false
}

function say(t: string) {
  hint.value = t
  window.setTimeout(() => {
    if (hint.value === t) hint.value = ''
  }, 2400)
}

async function insertName() {
  busy.value = true
  try {
    const n = await typePersonName()
    say(`已插入：${n}`)
  } catch (e) {
    say(errText(e))
  } finally {
    busy.value = false
  }
}

async function heading(level: 1 | 2 | 3) {
  busy.value = true
  try {
    // Word / WPS 的「标题 1/2/3」内置快捷键就是 Ctrl+Alt+1/2/3
    await pressCombo(`ctrl+alt+${level}`)
    say(`已发送「标题 ${level}」快捷键`)
  } catch (e) {
    say(errText(e))
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  if (!isTauri()) {
    name.value = '张三'
    return
  }
  un = await listen<string>('mini-person', (e) => {
    name.value = e.payload || ''
  })
})

onUnmounted(() => {
  window.removeEventListener('mousemove', onMove)
  window.removeEventListener('mouseup', onUp)
  un?.()
})
</script>

<template>
  <div class="mini">
    <header @mousedown="onDown">
      <span class="dot" />
      <span class="t">录入小窗</span>
      <div class="grow" />
      <button class="x" title="收起（Ctrl+Alt+M 再打开）" @click="miniHide()">
        <Icon name="x" :size="13" />
      </button>
    </header>

    <div class="who">
      <span v-if="name" class="nm ellipsis">{{ name }}</span>
      <span v-else class="nm empty">主界面还没选人</span>
    </div>

    <div class="acts">
      <button class="btn btn-primary" :disabled="busy || !name" @click="insertName">
        <Icon name="download" :size="13" />插入姓名
      </button>
      <button class="btn" :disabled="busy" title="给当前段落套 Word 的标题 2" @click="heading(2)">
        标题2
      </button>
      <button class="btn" :disabled="busy" title="给当前段落套 Word 的标题 3" @click="heading(3)">
        标题3
      </button>
    </div>

    <p class="hint">{{ hint || '光标放在 Word 里，按 Ctrl+Alt+N 直接插姓名' }}</p>
  </div>
</template>

<style scoped>
.mini {
  height: 100vh;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px 10px 10px;
  background: var(--panel);
  border: 1px solid var(--border-hi);
  border-radius: var(--radius-window);
  overflow: hidden;
}
header {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}
.dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--ok);
}
.t {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  font-weight: 600;
}
.grow {
  flex: 1;
}
.x {
  border: 0;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
  padding: 2px;
  border-radius: var(--radius-mini);
  display: grid;
  place-items: center;
}
.x:hover {
  color: var(--text);
  background: var(--card-hi);
}
.who {
  flex: none;
  padding: 2px 2px 0;
  min-width: 0;
}
.nm {
  font-size: var(--fs);
  font-weight: 600;
  color: var(--text);
}
.nm.empty {
  font-size: var(--fs);
  font-weight: 400;
  color: var(--text-dim);
}
.acts {
  display: flex;
  gap: 6px;
}
.acts .btn {
  flex: 1;
}
.acts .btn-primary {
  flex: 1.4;
}
.hint {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
