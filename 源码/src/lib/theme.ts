/**
 * 配色（8.1）：色值只在 theme.css 里，这里只负责"选哪一套"。
 * 用 html[data-theme] 切换，和 html[data-density] 互不相干。
 */
export type ThemeKey = 'night' | 'ink' | 'graphite' | 'forest' | 'sand' | 'ocean' | 'star'

export type ThemeMeta = { key: ThemeKey; name: string; desc: string }

export const THEMES: ThemeMeta[] = [
  { key: 'graphite', name: '原版石墨灰', desc: '默认，照 V1.0 原程序配色' },
  { key: 'night', name: '深空蓝紫', desc: '蓝紫底色' },
  { key: 'ink', name: '纯黑', desc: '苹果风，黑底系统蓝' },
  { key: 'forest', name: '墨林', desc: '低饱和绿，护眼' },
  { key: 'sand', name: '暖沙', desc: '偏暖棕，夜里不刺眼' },
  { key: 'ocean', name: '深海青', desc: '冷色蓝青' },
  { key: 'star', name: '靛蓝紫', desc: '紫调强调色' },
]

export const DEFAULT_THEME: ThemeKey = 'graphite'

/** 启动时先用缓存把主题挂上，避免"先闪一帧默认配色再变" */
const CACHE_KEY = 'zhengjian.theme'

export function isThemeKey(v: unknown): v is ThemeKey {
  return typeof v === 'string' && THEMES.some((t) => t.key === v)
}

export function applyTheme(v: string | null | undefined): ThemeKey {
  const key = isThemeKey(v) ? v : DEFAULT_THEME
  document.documentElement.dataset.theme = key
  try {
    localStorage.setItem(CACHE_KEY, key)
  } catch {
    /* 隐私模式写不了就只影响下次启动的第一帧，不影响本次 */
  }
  return key
}

export function cachedTheme(): ThemeKey {
  try {
    const v = localStorage.getItem(CACHE_KEY)
    return isThemeKey(v) ? v : DEFAULT_THEME
  } catch {
    return DEFAULT_THEME
  }
}
