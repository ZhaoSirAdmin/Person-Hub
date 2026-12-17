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

const SHARE_TIMEOUT_MS = 30000

/**
 * 带超时的请求：计时覆盖「发请求 + 读完响应体」全过程。
 * fetch 拿到响应头就返回了，主机中途卡住时读 body 仍可能一直挂着，
 * 所以 body 的读取也必须落在超时窗口里（超时会中止请求）。
 */
export async function fetchTimed<T>(
  input: RequestInfo | URL,
  init: RequestInit,
  ms: number,
  read: (res: Response) => Promise<T>
): Promise<T> {
  const ctl = new AbortController()
  const timer = setTimeout(() => ctl.abort(), ms)
  try {
    const res = await fetch(input, { ...init, signal: ctl.signal })
    return await read(res)
  } finally {
    clearTimeout(timer)
  }
}

/** 只需要响应头 / 不读 body 时用 */
export function fetchTimeout(
  input: RequestInfo | URL,
  init: RequestInit,
  ms: number
): Promise<Response> {
  return fetchTimed(input, init, ms, async (res) => res)
}

/** 请求超时 / 断网统一成这两句，别把英文 AbortError 丢给用户 */
export function netErrorText(e: unknown): string {
  const name = (e as { name?: string } | null)?.name
  return name === 'AbortError' ? '连接主机超时，请确认电脑上的程序还开着' : '连不上主机，检查是不是同一个 Wi-Fi'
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
  type Payload = {
    ok: boolean
    data?: unknown
    error?: { code?: string; message?: string }
  }
  let out: { status: number; data: Payload | null }
  try {
    out = await fetchTimed(
      '/api/invoke',
      {
        method: 'POST',
        headers,
        body: JSON.stringify({ cmd, args: args ?? {} }),
      },
      SHARE_TIMEOUT_MS,
      async (res) => {
        const text = await res.text()
        let data: Payload | null = null
        try {
          data = JSON.parse(text) as Payload
        } catch {
          /* 非 JSON 响应（比如网关错误页），下面统一按无效数据处理 */
        }
        return { status: res.status, data }
      }
    )
  } catch (e) {
    throw { code: 'NET', message: netErrorText(e) } as AppErr
  }
  const data = out.data
  if (!data || typeof data !== 'object') {
    throw { code: 'OTHER', message: `服务器返回了无效数据（HTTP ${out.status}）` } as AppErr
  }
  if (!data.ok) {
    const code = data.error?.code ?? 'OTHER'
    const message = data.error?.message ?? '操作失败，请重试'
    if (out.status === 401 || code === 'AUTH') shareAuthLost()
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
    // 桌面端命令偶尔直接 throw 字符串（比如 Tauri 越界报错），别丢掉原始信息
    if (typeof e === 'string') throw { code: 'OTHER', message: e } as AppErr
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
