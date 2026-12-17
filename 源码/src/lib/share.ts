/**
 * 局域网共享的登录门：手机上第一次打开要先输访问口令，换一枚 12 小时有效的令牌。
 *
 * 刻意用最土的办法（原生 DOM + 一次 reload）：
 * 登录只发生一次，没必要为它拉起整个 Vue 应用；令牌存 localStorage，刷新后直接进。
 */
import { fetchTimed, isShareMode, netErrorText, setShareToken, shareToken } from '../api/client'

type Ping = { ok?: boolean; name?: string; loginRequired?: boolean }

async function ping(): Promise<Ping | null> {
  try {
    return await fetchTimed('/api/ping', { cache: 'no-store' }, 8000, async (r) => {
      if (!r.ok) return null
      const text = await r.text()
      try {
        return JSON.parse(text) as Ping
      } catch {
        return null
      }
    })
  } catch {
    return null
  }
}

/** 验证一下现有令牌还有效（过期 / 服务异常都当没有，别把坏令牌当有效） */
async function tokenAlive(): Promise<boolean> {
  try {
    return await fetchTimed(
      '/api/invoke',
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'x-zj-token': shareToken() },
        body: JSON.stringify({ cmd: 'app_info', args: {} }),
      },
      8000,
      async (r) => {
        if (!r.ok) return false
        const text = await r.text()
        try {
          const d = JSON.parse(text) as { ok?: boolean }
          return d.ok === true
        } catch {
          return false
        }
      }
    )
  } catch {
    return false
  }
}

function renderLogin(name: string) {
  const wrap = document.createElement('div')
  wrap.setAttribute('data-zj-login', '1')
  wrap.innerHTML = `
    <div class="zj-login-card">
      <div class="zj-login-title">${name}</div>
      <p class="zj-login-desc">这台电脑开了局域网共享，输入访问口令就能用。</p>
      <input class="zj-login-input" type="password" inputmode="numeric" placeholder="访问口令" autocomplete="off" />
      <div class="zj-login-err"></div>
      <button class="zj-login-btn" type="button">进入</button>
      <p class="zj-login-foot">口令在电脑上的「设置 → 局域网共享」里看</p>
    </div>
    <style>
      [data-zj-login] {
        position: fixed; inset: 0; z-index: 9999;
        display: grid; place-items: center;
        background: #0b0d10; color: #e8eaed;
        font: 14px/1.6 system-ui, "Segoe UI", "Microsoft YaHei", sans-serif;
      }
      .zj-login-card {
        width: min(360px, 86vw); padding: 28px 24px;
        background: #14171c; border: 1px solid #23272e; border-radius: 16px;
      }
      .zj-login-title { font-size: 17px; font-weight: 600; margin-bottom: 6px; }
      .zj-login-desc { color: #9aa0a6; margin: 0 0 18px; font-size: 13px; }
      .zj-login-input {
        width: 100%; box-sizing: border-box; height: 40px; padding: 0 12px;
        background: #0b0d10; color: #e8eaed; font-size: 15px; letter-spacing: 2px;
        border: 1px solid #2b3038; border-radius: 10px; outline: none;
      }
      .zj-login-input:focus { border-color: #5b8fe8; }
      .zj-login-err { min-height: 18px; color: #ff6b6b; font-size: 12px; margin: 6px 0 2px; }
      .zj-login-btn {
        width: 100%; height: 40px; border: 0; border-radius: 10px;
        background: #5b8fe8; color: #fff; font-size: 15px; cursor: pointer;
      }
      .zj-login-btn:disabled { opacity: .6; cursor: default; }
      .zj-login-foot { color: #6b7280; font-size: 12px; margin: 14px 0 0; }
    </style>`
  document.body.appendChild(wrap)

  const input = wrap.querySelector<HTMLInputElement>('.zj-login-input')!
  const btn = wrap.querySelector<HTMLButtonElement>('.zj-login-btn')!
  const err = wrap.querySelector<HTMLElement>('.zj-login-err')!

  const submit = async () => {
    const password = input.value.trim()
    if (!password) {
      err.textContent = '先输口令'
      return
    }
    btn.disabled = true
    err.textContent = ''
    try {
      type LoginResp = {
        ok?: boolean
        data?: { token?: string }
        error?: { message?: string }
      }
      const data = await fetchTimed(
        '/api/login',
        {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ password }),
        },
        12000,
        async (res) => {
          const text = await res.text()
          try {
            return JSON.parse(text) as LoginResp
          } catch {
            return null
          }
        }
      )
      if (data?.ok && data.data?.token) {
        setShareToken(data.data.token)
        location.reload()
        return
      }
      err.textContent = data?.error?.message ?? '口令不对'
    } catch (e) {
      err.textContent = netErrorText(e)
    } finally {
      btn.disabled = false
    }
  }

  btn.addEventListener('click', submit)
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') void submit()
  })
  setTimeout(() => input.focus(), 50)
}

/** 共享页连不上主机（或主机共享服务没开）：给个提示 + 重试，别把半残的界面挂上去 */
function renderOffline() {
  const wrap = document.createElement('div')
  wrap.setAttribute('data-zj-offline', '1')
  wrap.innerHTML = `
    <div class="zj-offline-card">
      <div class="zj-offline-title">连不上这台电脑</div>
      <p class="zj-offline-desc">确认电脑上的证件管家还开着、已开启局域网共享，并且手机和电脑在同一个 Wi-Fi。</p>
      <button class="zj-offline-btn" type="button">重新加载</button>
    </div>
    <style>
      [data-zj-offline] {
        position: fixed; inset: 0; z-index: 9999;
        display: grid; place-items: center;
        background: #0b0d10; color: #e8eaed;
        font: 14px/1.6 system-ui, "Segoe UI", "Microsoft YaHei", sans-serif;
      }
      .zj-offline-card {
        width: min(340px, 86vw); padding: 26px 24px;
        background: #14171c; border: 1px solid #23272e; border-radius: 16px;
      }
      .zj-offline-title { font-size: 17px; font-weight: 600; margin-bottom: 8px; }
      .zj-offline-desc { color: #9aa0a6; margin: 0 0 18px; font-size: 13px; }
      .zj-offline-btn {
        width: 100%; height: 40px; border: 0; border-radius: 10px;
        background: #5b8fe8; color: #fff; font-size: 15px; cursor: pointer;
      }
    </style>`
  document.body.appendChild(wrap)
  wrap.querySelector<HTMLButtonElement>('.zj-offline-btn')?.addEventListener('click', () => location.reload())
}

/**
 * 桌面端、开发预览、非共享页都直接放行；只有「共享页 + 需要口令 + 令牌无效」才拦。
 */
export async function ensureShareAuth(): Promise<boolean> {
  if (!isShareMode()) return true
  const info = await ping()
  if (!info?.ok) {
    // dev 预览本来就没人应答 ping，继续走假数据看界面；真共享页连不上就停在提示页
    if (import.meta.env.DEV) return true
    renderOffline()
    return false
  }
  if (!info.loginRequired) return true

  if (shareToken() && (await tokenAlive())) return true
  setShareToken('')
  renderLogin(info.name ?? '证件管家')
  return false
}

/** 手机端把生成的 docx 拉下来（<a download> 带不了自定义头，只能 fetch 成 blob） */
export async function downloadShared(path: string): Promise<void> {
  const headers: Record<string, string> = {}
  const token = shareToken()
  if (token) headers['x-zj-token'] = token
  let out: { ok: true; blob: Blob; name: string } | { ok: false; message: string }
  try {
    out = await fetchTimed(
      `/api/download?path=${encodeURIComponent(path)}`,
      { headers },
      120000,
      async (res) => {
        if (!res.ok) {
          const msg = await res.text().catch(() => '下载失败')
          return { ok: false as const, message: msg || '下载失败' }
        }
        const disposition = res.headers.get('content-disposition') ?? ''
        const m = /filename\*=UTF-8''([^;]+)/i.exec(disposition)
        let name = 'download'
        if (m?.[1]) {
          try {
            name = decodeURIComponent(m[1])
          } catch {
            /* 文件名编码坏了就用默认名，别让整个下载失败 */
          }
        }
        const blob = await res.blob()
        return { ok: true as const, blob, name }
      }
    )
  } catch (e) {
    throw { code: 'NET', message: netErrorText(e) } as { code: string; message: string }
  }
  if (!out.ok) {
    throw { code: 'OTHER', message: out.message } as { code: string; message: string }
  }
  const { blob, name } = out
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = name
  document.body.appendChild(a)
  a.click()
  a.remove()
  setTimeout(() => URL.revokeObjectURL(url), 2000)
}
