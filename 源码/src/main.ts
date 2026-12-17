import { createApp } from 'vue'
import App from './App.vue'
import './styles/theme.css'
import { applyDensity } from './lib/density'
import { applyTheme, cachedTheme } from './lib/theme'
import { ensureShareAuth } from './lib/share'
import { safeWin } from './lib/win'

let mounted = false

/**
 * 界面起不来时的兜底。
 *
 * 主窗在 tauri.conf.json 里是 visible:false —— 只有前端跑起来才会自己 show。
 * 前端一旦在挂载前抛错（配置读不出来、某个模块初始化炸了），窗口就一直藏着，
 * 用户能看到的只有「双击了没反应」。所以这里既把原因写进页面，也把窗口强行显出来。
 */
function bootFail(reason: unknown) {
  if (mounted || typeof document === 'undefined') return
  const win = safeWin()
  void win?.show().catch(() => {})

  let msg = '未知错误'
  try {
    msg = reason instanceof Error ? reason.message : String(reason ?? msg)
  } catch {
    /* 连 toString 都炸就算了，保留默认文案 */
  }

  const box = document.createElement('div')
  box.setAttribute('role', 'alert')
  box.style.cssText = [
    'position:fixed',
    'inset:0',
    'z-index:99999',
    'display:flex',
    'flex-direction:column',
    'gap:12px',
    'justify-content:center',
    'align-items:center',
    'padding:32px',
    'box-sizing:border-box',
    'background:#14171c',
    'color:#e8eaed',
    'text-align:center',
    'font:14px/1.7 "Microsoft YaHei", system-ui, sans-serif',
    'user-select:text',
  ].join(';')

  const title = document.createElement('div')
  title.style.cssText = 'font-size:17px;font-weight:600'
  title.textContent = '证件管家没能打开界面'

  const hint = document.createElement('div')
  hint.style.cssText = 'max-width:620px;color:#9aa0a6'
  hint.textContent =
    '程序已经启动，但页面没有跑起来。多数情况是安全软件拦住了界面进程，或 WebView2 运行时异常：' +
    '在 360 / 火绒的提示里选「允许」，或在「设置 › 应用」里修复 Microsoft Edge WebView2 Runtime 之后重开本程序。'

  const detail = document.createElement('div')
  detail.style.cssText = 'max-width:620px;color:#6b7280;font-size:12px;word-break:break-all'
  detail.textContent = `错误详情：${msg}　日志：程序目录\\data\\log\\app-日期.log`

  box.append(title, hint, detail)
  document.body.appendChild(box)
}

// 挂载阶段任何漏网的错误都别静默吞掉（挂载成功后正常业务错误走 toast）
window.addEventListener('error', (e) => bootFail(e.error ?? e.message))
window.addEventListener('unhandledrejection', (e) => bootFail(e.reason))

performance.mark('app-start')
applyDensity()
// 先用上次选的那套配色挂上，避免第一帧闪一下默认色；真实值以 settings.json 为准
applyTheme(cachedTheme())

// 浏览器预览时给 html 一层底色，免得窗口外露出白边（exe 里不会走到这个分支）
if (!('__TAURI_INTERNALS__' in window)) {
  document.documentElement.classList.add('dev-preview')
}

// 局域网共享页先过口令这一关；桌面端、开发预览都直接放行
void (async () => {
  try {
    if (!(await ensureShareAuth())) return
    createApp(App).mount('#app')
    mounted = true

    requestAnimationFrame(() => {
      performance.mark('first-paint')
      const t = performance.measure('boot', 'app-start', 'first-paint')
      console.log(`[perf] 首屏 ${t.duration.toFixed(0)}ms`)
    })
  } catch (e) {
    bootFail(e)
  }
})()
