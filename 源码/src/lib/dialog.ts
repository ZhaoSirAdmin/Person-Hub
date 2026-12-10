/**
 * 主窗这一侧的「弹对话框」入口。
 *
 * 用法跟 await 一个确认框一样：const r = await openDialog('person', {...})
 * 返回 null 表示用户取消了（点 × / Esc / 被下一个对话框顶掉）。
 *
 * 底下是：dlg_open 把内容交给 Rust → 独立窗口显示 → 窗口里点完 → dlg_done 发回结果
 * → 这里收到 dlg-done 事件，把 Promise 兑现。
 */
import { listen } from '@tauri-apps/api/event'
import { isTauri } from '../api/client'
import { dlgOpen } from '../api/panes'

export type DialogKind =
  | 'confirm'
  | 'choice'
  | 'person'
  | 'cert'
  | 'plan'
  | 'import'
  | 'mapping'
  | 'preview'
  | 'types'

/**
 * 每种对话框的起始尺寸。
 * 宽是按内容定的（表格类给宽，表单类给窄）；高只是个起步值，
 * 窗口里的页面量完真实高度会自己收，见 DialogHost.vue。
 */
const SIZE: Record<DialogKind, { w: number; h: number }> = {
  confirm: { w: 460, h: 250 },
  choice: { w: 520, h: 280 },
  person: { w: 480, h: 420 },
  cert: { w: 500, h: 420 },
  plan: { w: 760, h: 620 },
  import: { w: 640, h: 560 },
  mapping: { w: 680, h: 600 },
  preview: { w: 900, h: 700 },
  types: { w: 560, h: 640 },
}

type Resolver = (r: unknown) => void

let pending: Resolver | null = null
let bridge: Promise<void> | null = null

/** 结果通道只装一次 */
function ensureBridge() {
  if (!bridge) {
    bridge = listen<string>('dlg-done', (e) => {
      let r: unknown = null
      try {
        r = JSON.parse(e.payload)
      } catch {
        r = null
      }
      // { cancelled: true } 一律当「没选」，调用方只管判断 null
      if (r && typeof r === 'object' && (r as { cancelled?: boolean }).cancelled) r = null
      const p = pending
      pending = null
      p?.(r)
    }).then(() => undefined)
  }
  return bridge
}

export async function openDialog<T = Record<string, unknown>>(
  kind: DialogKind,
  payload: unknown
): Promise<T | null> {
  if (!isTauri()) {
    // 浏览器里跑（pnpm dev）：开个新窗口看界面，拿不到返回值
    const q = new URLSearchParams({ kind, payload: JSON.stringify(payload) })
    window.open(`/dialog.html?${q.toString()}`, '_blank', 'width=760,height=640')
    return null
  }
  await ensureBridge()

  // 上一个还没回话就被顶掉：当它取消了，不然那个 Promise 永远挂着
  const prev = pending
  pending = null
  prev?.(null)

  const s = SIZE[kind]
  const p = new Promise<T | null>((resolve) => {
    pending = resolve as Resolver
  })
  try {
    await dlgOpen(kind, JSON.stringify(payload ?? {}), s.w, s.h)
  } catch (e) {
    // 窗口建不出来（极少见）：当取消处理，别把异常甩给调用方去接
    pending = null
    console.error('[dialog] 打不开对话框窗口', e)
    return null
  }
  return p
}
