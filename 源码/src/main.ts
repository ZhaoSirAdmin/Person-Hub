import { createApp } from 'vue'
import App from './App.vue'
import './styles/theme.css'
import { applyDensity } from './lib/density'
import { applyTheme, cachedTheme } from './lib/theme'
import { ensureShareAuth } from './lib/share'

performance.mark('app-start')
applyDensity()
// 先用上次选的那套配色挂上，避免第一帧闪一下默认色；真实值以 settings.json 为准
applyTheme(cachedTheme())

// 浏览器预览时给 html 一层底色，免得窗口外露出白边（exe 里不会走到这个分支）
if (!('__TAURI_INTERNALS__' in window)) {
  document.documentElement.classList.add('dev-preview')
}

// 局域网共享页先过口令这一关；桌面端、开发预览都直接放行
void ensureShareAuth().then((pass) => {
  if (!pass) return
  createApp(App).mount('#app')

  requestAnimationFrame(() => {
    performance.mark('first-paint')
    const t = performance.measure('boot', 'app-start', 'first-paint')
    console.log(`[perf] 首屏 ${t.duration.toFixed(0)}ms`)
  })
})
