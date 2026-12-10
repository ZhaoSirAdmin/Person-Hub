import { createApp } from 'vue'
import DialogHost from './DialogHost.vue'
import './styles/theme.css'
import { applyDensity } from './lib/density'
import { applyTheme, cachedTheme } from './lib/theme'

applyDensity()
// 先用缓存挂上配色，避免第一帧闪默认色；真实值由主窗通过 settings-changed 推过来
applyTheme(cachedTheme())

if (!('__TAURI_INTERNALS__' in window)) {
  document.documentElement.classList.add('dev-preview')
}

createApp(DialogHost).mount('#app')
