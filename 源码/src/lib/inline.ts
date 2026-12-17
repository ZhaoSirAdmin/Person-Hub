/**
 * 页面内小提示 / 输入框 / 确认框（照 V1.0 的 tip / askTextDialog / confirmDialog）。
 *
 * 为什么不用独立的对话框窗口：换行替换、分列、列对比在「桌面小窗 / 模块小窗」里也要弹
 * 预设命名、覆盖确认这些框；小窗是置顶窗口，独立对话框会被压在小窗后面看不见。
 * 放在同一个页面里（fixed 覆盖层）就跟 V1.0 一样，主界面和小窗都好使。
 *
 * 用法是命令式的：`await askText(...)` / `await askConfirm(...)` / `tip(...)`，
 * 渲染由挂在 App.vue 和各小窗里的 <InlineHost /> 负责。
 */
import { reactive } from 'vue'

export type TipKind = 'info' | 'ok' | 'warn' | 'error'

type PromptReq = {
  title: string
  message: string
  value: string
  resolve: (v: string | null) => void
}

type ConfirmReq = {
  title: string
  message: string
  resolve: (v: boolean) => void
}

export const inline = reactive({
  tip: null as { title: string; text: string; kind: TipKind } | null,
  prompt: null as PromptReq | null,
  confirm: null as ConfirmReq | null,
})

let tipTimer = 0

export function tip(title: string, text = '', kind: TipKind = 'info') {
  inline.tip = { title, text, kind }
  window.clearTimeout(tipTimer)
  tipTimer = window.setTimeout(
    () => {
      inline.tip = null
    },
    kind === 'error' ? 4200 : 2600
  )
}

export function dismissTip() {
  inline.tip = null
}

export function askText(title: string, message: string, defaultValue = ''): Promise<string | null> {
  return new Promise((resolve) => {
    // 上一个没回话就被顶掉：当它取消，别让 Promise 一直挂着
    inline.prompt?.resolve(null)
    inline.prompt = { title, message, value: defaultValue, resolve }
  })
}

export function resolvePrompt(value: string | null) {
  const p = inline.prompt
  inline.prompt = null
  p?.resolve(value)
}

export function askConfirm(title: string, message: string): Promise<boolean> {
  return new Promise((resolve) => {
    inline.confirm?.resolve(false)
    inline.confirm = { title, message, resolve }
  })
}

export function resolveConfirm(ok: boolean) {
  const c = inline.confirm
  inline.confirm = null
  c?.resolve(ok)
}
