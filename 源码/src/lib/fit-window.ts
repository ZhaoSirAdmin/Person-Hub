import {
  getCurrentWindow,
  LogicalPosition,
  LogicalSize,
} from '@tauri-apps/api/window'

const BASE_W = 1280
const BASE_H = 760
/** 允许缩到的最小值；屏幕比这还小时按屏幕再降 */
const FLOOR_W = 900
const FLOOR_H = 560
const MARGIN = 24

/** 按当前屏幕算一组「放得下」的尺寸：宽高都不许超过可用区，最小值也跟着屏幕降 */
export function screenBox() {
  const aw = Math.max(640, Math.floor(window.screen?.availWidth ?? 1280))
  const ah = Math.max(480, Math.floor(window.screen?.availHeight ?? 720))

  const maxW = Math.min(BASE_W, aw - MARGIN)
  const maxH = Math.min(BASE_H, ah - MARGIN)
  const minW = Math.min(FLOOR_W, maxW)
  const minH = Math.min(FLOOR_H, maxH)

  const w = Math.round(Math.min(maxW, Math.max(minW, aw * 0.82)))
  const h = Math.round(Math.min(maxH, Math.max(minH, ah * 0.86)))
  return { w, h, minW, minH, maxW, maxH }
}

/** 首次启动：按屏幕八成、居中、不最大化（8.10） */
export async function fitWindowToScreen() {
  const win = getCurrentWindow()
  const { w, h, minW, minH } = screenBox()
  // 先设最小值，再设尺寸：否则配置里的 minWidth 会把窗口顶出屏幕
  await win.setMinSize(new LogicalSize(minW, minH))
  await win.setSize(new LogicalSize(w, h))
  await win.center()
  await win.show()
}

/** 恢复上次位置：超出屏幕就回中心（8.10 规则 5） */
export async function restoreWindow(saved: { x: number; y: number; w: number; h: number }) {
  const win = getCurrentWindow()
  const { minW, minH } = screenBox()

  const availW = Math.max(640, Math.floor(window.screen?.availWidth ?? 1280))
  const availH = Math.max(480, Math.floor(window.screen?.availHeight ?? 720))
  const availL = window.screen?.availLeft ?? 0
  const availT = window.screen?.availTop ?? 0

  // 上限只认屏幕，不再卡在 1280 —— 用户拉多大就记住多大
  const w = Math.round(Math.min(availW, Math.max(minW, saved.w)))
  const h = Math.round(Math.min(availH, Math.max(minH, saved.h)))

  await win.setMinSize(new LogicalSize(minW, minH))
  await win.setSize(new LogicalSize(w, h))

  // 只要标题栏还留得下一截在屏内就照原样放（允许多屏的负坐标），否则回中心
  const x = Math.round(saved.x)
  const y = Math.round(saved.y)
  const titleBarVisible =
    x + w > availL + 80 &&
    x < availL + availW - 80 &&
    y + h > availT + 40 &&
    y < availT + availH - 40

  if (titleBarVisible) {
    await win.setPosition(new LogicalPosition(x, y))
  } else {
    await win.center()
  }
  await win.show()
}

/**
 * 记窗口尺寸/位置：Tauri 的 outerPosition / outerSize 给的是**物理像素**，
 * 而 setSize / setPosition 收的是逻辑像素。以前直接存物理值再当逻辑值用，
 * 125% 缩放的屏上每开一次窗口就放大 1.25 倍，越用越大 —— 这里统一折成逻辑值。
 */
export async function currentWindowState() {
  const win = getCurrentWindow()
  const [pos, size, maxed, scale] = await Promise.all([
    win.outerPosition(),
    win.outerSize(),
    win.isMaximized(),
    win.scaleFactor().catch(() => window.devicePixelRatio || 1),
  ])
  if (maxed) return null
  const s = scale > 0 ? scale : 1
  return {
    x: Math.round(pos.x / s),
    y: Math.round(pos.y / s),
    w: Math.round(size.width / s),
    h: Math.round(size.height / s),
  }
}
