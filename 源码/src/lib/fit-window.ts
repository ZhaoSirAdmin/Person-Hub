import {
  availableMonitors,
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

/** 一块屏的工作区（逻辑像素，已扣掉任务栏） */
interface Area {
  x: number
  y: number
  w: number
  h: number
}

function clamp(v: number, lo: number, hi: number) {
  // hi < lo（窗口比屏幕还大）时以 lo 为准，别把坐标算成负数
  return Math.min(Math.max(v, lo), Math.max(lo, hi))
}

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

/**
 * 所有屏幕的工作区，统一折成逻辑像素。
 *
 * 为什么不用 `screen.availLeft / availTop`：那是非标准属性（Chromium 根本没实现，
 * 取到的永远是 undefined），而且 `screen.availWidth` 只反映主屏 —— 多屏 / 缩放屏上
 * 算出来的位置会把窗口甩到屏幕外。Tauri 的 `availableMonitors()` 给的是每块屏的
 * 真实工作区（物理像素），除以各自的 scaleFactor 就是逻辑像素，能直接喂给 setPosition。
 */
async function workAreas(): Promise<Area[]> {
  const win = getCurrentWindow()
  const fallbackScale = await win.scaleFactor().catch(() => window.devicePixelRatio || 1)
  const fs = fallbackScale > 0 ? fallbackScale : 1

  const list = await availableMonitors().catch(() => [])
  const areas: Area[] = list
    .filter((m) => m.workArea && m.workArea.size.width > 0)
    .map((m) => {
      const s = m.scaleFactor > 0 ? m.scaleFactor : fs
      return {
        x: m.workArea.position.x / s,
        y: m.workArea.position.y / s,
        w: m.workArea.size.width / s,
        h: m.workArea.size.height / s,
      }
    })

  // 拿不到屏幕信息时退回 window.screen（至少能保证在主屏里）
  if (!areas.length) {
    const aw = Math.max(640, Math.floor(window.screen?.availWidth ?? 1280))
    const ah = Math.max(480, Math.floor(window.screen?.availHeight ?? 720))
    areas.push({ x: 0, y: 0, w: aw, h: ah })
  }
  return areas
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

/**
 * 恢复上次位置（8.10 规则 5）。
 *
 * 以前只检查「标题栏还露着没」，窗口右半边整个挂到屏幕外也算通过 —— 用户看到的是
 * 窗口一半在屏幕外、右边按钮点不到。现在按「上次那扇窗落在哪块屏」来夹：
 * 尺寸不超那块屏的工作区，位置四边都不许越界；窗口中心不在任何屏上就回主屏居中。
 */
export async function restoreWindow(saved: { x: number; y: number; w: number; h: number }) {
  const win = getCurrentWindow()
  const { minW, minH } = screenBox()
  const areas = await workAreas()

  // 上次的窗口中心落在哪块屏上，就按那块屏恢复（找不到就用第一块 = 主屏）
  const cx = saved.x + saved.w / 2
  const cy = saved.y + saved.h / 2
  const home =
    areas.find((a) => cx >= a.x && cx < a.x + a.w && cy >= a.y && cy < a.y + a.h) ?? areas[0]

  // 上限只认这块屏，不再卡在 1280 —— 用户拉多大就记住多大
  const w = Math.round(Math.min(home.w, Math.max(minW, saved.w)))
  const h = Math.round(Math.min(home.h, Math.max(minH, saved.h)))
  // 四边都夹进工作区：右下角也不会再挂到屏幕外
  const x = Math.round(clamp(saved.x, home.x, home.x + home.w - w))
  const y = Math.round(clamp(saved.y, home.y, home.y + home.h - h))

  await win.setMinSize(new LogicalSize(minW, minH))
  await win.setSize(new LogicalSize(w, h))
  await win.setPosition(new LogicalPosition(x, y))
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
