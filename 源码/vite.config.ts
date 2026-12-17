import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  // 构建时间戳：侧栏版本号上悬停能看到，用来分辨"我跑的是不是最新那版"
  define: {
    __BUILD_TIME__: JSON.stringify(
      new Date().toLocaleString('zh-CN', { hour12: false })
    ),
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: 'chrome105',
    rollupOptions: {
      // 六个入口：主窗 + 录入小窗 + 对话框窗 + 设置窗 + 两个工具小窗
      input: {
        main: 'index.html',
        mini: 'mini.html',
        dialog: 'dialog.html',
        settings: 'settings.html',
        tools: 'tools.html',
        compare: 'compare.html',
      },
    },
  },
})
