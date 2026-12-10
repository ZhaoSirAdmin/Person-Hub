import { createApp } from 'vue'
import SettingsWindow from './SettingsWindow.vue'
import './styles/theme.css'
import { applyDensity } from './lib/density'
import { applyTheme, cachedTheme } from './lib/theme'

applyDensity()
applyTheme(cachedTheme())

if (!('__TAURI_INTERNALS__' in window)) {
  document.documentElement.classList.add('dev-preview')
}

createApp(SettingsWindow).mount('#app')
