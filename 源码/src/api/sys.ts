import { call } from './client'
import type { AppInfo, ImageData, ScanReport, Settings } from '../types'

export const checkPath = (path: string) =>
  call<{ exists: boolean; isDir: boolean }>('check_path', { path })

export const scanRoot = (root: string) => call<ScanReport>('scan_root', { root })

export const loadSettings = () => call<Settings>('load_settings')

export const saveSettings = (settings: Settings) => call<void>('save_settings', { settings })

export const appInfo = () => call<AppInfo>('app_info')

export const readImage = (path: string, max = 800) => call<ImageData>('read_image', { path, max })

export const openPath = (path: string) => call<void>('open_path', { path })

export const miniSetPerson = (name: string) => call<void>('mini_set_person', { name })
export const miniOpen = () => call<void>('mini_open')
export const miniHide = () => call<void>('mini_hide')
export const typePersonName = () => call<string>('type_person_name')
export const pressCombo = (combo: string) => call<void>('press_combo', { combo })

/** 改完快捷键重新注册；返回注册失败的那几条 */
export const hotkeysApply = () => call<string[]>('hotkeys_apply', {})

/** 局域网共享状态（端口、可访问地址） */
export type ShareStatus = {
  running: boolean
  port: number
  urls: string[]
  allowAnonymous: boolean
}

export const shareGetStatus = () => call<ShareStatus>('share_get_status')

export const shareApply = (
  enabled: boolean,
  port: number,
  password: string,
  allowAnonymous: boolean
) => call<ShareStatus>('share_apply', { enabled, port, password, allowAnonymous })
