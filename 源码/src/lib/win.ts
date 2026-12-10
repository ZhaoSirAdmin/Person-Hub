import { getCurrentWindow, type Window } from '@tauri-apps/api/window'

/** 浏览器里没有 Tauri 运行时，getCurrentWindow() 会直接抛错，统一在这里挡住 */
export function safeWin(): Window | null {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return null
  try {
    return getCurrentWindow()
  } catch {
    return null
  }
}
