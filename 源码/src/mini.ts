import { createApp } from 'vue'
import Mini from './Mini.vue'
import './styles/theme.css'
import { applyDensity } from './lib/density'
import { applyTheme, cachedTheme } from './lib/theme'

applyDensity()
applyTheme(cachedTheme())
createApp(Mini).mount('#app')
