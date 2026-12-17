import { call } from './client'

/** 对话框窗口里正在显示的东西（kind + 主窗塞过来的 JSON + 窗口宽度） */
export type DialogPayload = { kind: string; payload: string; width: number }

/** 主窗：弹一个对话框（内容先存在 Rust 那边，窗口页面自己来取） */
export const dlgOpen = (kind: string, payload: string, width: number, height: number) =>
  call<void>('dlg_open', { kind, payload, width, height })

/** 对话框页面：我该显示什么 */
export const dlgCurrent = () => call<DialogPayload | null>('dlg_current')

/** 对话框页面：收工，把结果丢回主窗 */
export const dlgDone = (result: string) => call<void>('dlg_done', { result })

/** 打开设置窗口；group 传了就直接翻到那一组（如 'files' = 文件与数据） */
export const settingsOpen = (group?: string) =>
  call<void>('settings_open', { group: group ?? null })
export const settingsHide = () => call<void>('settings_hide')

/** 录入小窗现在开着没有 */
export const miniState = () => call<boolean>('mini_state')
