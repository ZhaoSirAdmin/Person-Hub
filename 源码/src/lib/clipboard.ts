/**
 * 复制到剪贴板。
 *
 * WebView2 里 navigator.clipboard 有时候会被判成非安全上下文（tauri:// 协议），
 * 所以留一条 execCommand 的兜底：先试新 API，失败再退回隐藏 textarea。
 */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    /* 落到下面 */
  }
  try {
    const ta = document.createElement('textarea')
    ta.value = text
    ta.setAttribute('readonly', '')
    ta.style.position = 'fixed'
    ta.style.top = '-1000px'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    const ok = document.execCommand('copy')
    document.body.removeChild(ta)
    return ok
  } catch {
    return false
  }
}
