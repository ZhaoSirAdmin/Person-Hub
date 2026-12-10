import { invoke } from '@tauri-apps/api/core'
import type { AppErr } from '../types'

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in (window as object)
}

/** 浏览器打开局域网共享页时（http/https 且不是 Tauri），请求走 /api/invoke */
export function isShareMode(): boolean {
  if (isTauri() || typeof location === 'undefined') return false
  const http = location.protocol === 'http:' || location.protocol === 'https:'
  if (!http) return false
  // 开发预览时默认按「本地假数据」走，想专门看共享页就加 ?share=1
  if (import.meta.env.DEV) {
    return new URLSearchParams(location.search).get('share') === '1'
  }
  return true
}

const TOKEN_KEY = 'zj_share_token'

export function shareToken(): string {
  try {
    return localStorage.getItem(TOKEN_KEY) ?? ''
  } catch {
    return ''
  }
}

export function setShareToken(t: string) {
  try {
    if (t) localStorage.setItem(TOKEN_KEY, t)
    else localStorage.removeItem(TOKEN_KEY)
  } catch {
    /* 隐私模式下写不了，就每次都要输口令 */
  }
}

/** 401 时清令牌并让页面回到登录屏 */
function shareAuthLost() {
  setShareToken('')
  if (typeof location !== 'undefined') location.reload()
}

async function shareInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' }
  const token = shareToken()
  if (token) headers['x-zj-token'] = token
  const res = await fetch('/api/invoke', {
    method: 'POST',
    headers,
    body: JSON.stringify({ cmd, args: args ?? {} }),
  })
  const data = (await res.json().catch(() => null)) as
    | { ok: boolean; data?: unknown; error?: { code?: string; message?: string } }
    | null
  if (!data) throw { code: 'OTHER', message: '服务器返回了无效数据' } as AppErr
  if (!data.ok) {
    const code = data.error?.code ?? 'OTHER'
    const message = data.error?.message ?? '操作失败，请重试'
    if (res.status === 401 || code === 'AUTH') shareAuthLost()
    throw { code, message } as AppErr
  }
  return data.data as T
}

/**
 * 前端页面不许直接 invoke，一律走这里（5.1 规则 5）。
 * 错误统一成 { code, message }，只有这两类值得弹给用户，其余记日志 + 通用提示。
 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    // 局域网共享页：走 HTTP，命令由主机上的同一套 Rust 逻辑执行。
    // dev 下 ?share=1 只是看个界面，数据仍走假数据，别真去请求 vite。
    if (isShareMode() && !import.meta.env.DEV) return shareInvoke<T>(cmd, args)
    // 浏览器里开发/预览时用内存假数据，打包后这段会被摇掉
    if (import.meta.env.DEV) {
      const mod = await import('./mock')
      return mod.mockCall(cmd, args) as Promise<T>
    }
    throw { code: 'OTHER', message: '这个功能只能在桌面程序里使用' } as AppErr
  }
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    const err = (typeof e === 'object' && e !== null ? e : {}) as Partial<AppErr>
    throw {
      code: err.code ?? 'OTHER',
      message: err.message ?? '操作失败，请重试',
    } as AppErr
  }
}

export function errText(e: unknown): string {
  const err = (typeof e === 'object' && e !== null ? e : {}) as Partial<AppErr>
  return err.message || '操作失败，请重试'
}
