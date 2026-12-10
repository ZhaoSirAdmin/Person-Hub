/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<Record<string, unknown>, Record<string, unknown>, unknown>
  export default component
}

/** 打包时注入的构建时间（vite.config.ts 的 define） */
declare const __BUILD_TIME__: string
