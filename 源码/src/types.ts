export type Cert = {
  fileName: string
  certType: string
  ext: string
  size: number
  modified: number
  path: string
  previewable: boolean
}

export type Person = {
  dirName: string
  name: string
  idCard: string
  path: string
  certs: Cert[]
  types: string[]
  issues: string[]
  missing: string[]
  updated: number
}

export type ScanReport = {
  root: string
  persons: Person[]
  totalCerts: number
  issueCount: number
  scannedAt: string
  elapsedMs: number
}

export type PersonChange = {
  newDirName: string
  renamedFiles: number
  failed: string[]
}

export type RenamePlanItem = {
  id: string
  kind: 'dir' | 'file'
  dirRel: string
  fromRel: string
  toRel: string
  reason: string
}

export type RenameReport = { done: number; failed: string[] }

export type ExcelRow = { row: number; name: string; idCard: string; error: string }

export type ImportReport = { created: string[]; skipped: string[]; failed: string[] }

export type Settings = {
  schemaVersion: number
  rootDir: string
  /** 常用名单目录：切过的目录按先后记着（最多 8 个，只在设置里切换用） */
  rootRecent?: string[]
  maskId: boolean
  /** 配色方案（8.1）：night / ink / graphite / forest / sand / ocean */
  theme: string
  /** 证件汇编存到哪；空 = 程序自己的 data/export */
  exportDir?: string
  /** 照片分类/反向匹配落到哪；空 = 名单目录 */
  intakeDest?: string
  /** 三个模块打开时默认勾选的证件类型；空 = 一个都不勾 */
  defaultCertTypes?: string[]
  /** 侧栏显示「缺身份证」这一项 */
  sideMissing?: boolean
  /** 侧栏显示「命名 / 号码异常」这一项 */
  sideIssue?: boolean
  /** 侧栏按哪些证件生成「有X / 无X」两项（默认保安员证） */
  sideCertTypes?: string[]
  /** 顶部统计显示哪几项：people 人员 / certs 证件 / issue 异常 */
  statItems?: string[]
  /** 局域网共享：开着才监听端口 */
  shareEnabled?: boolean
  sharePort?: number
  sharePassword?: string
  shareAllowAnonymous?: boolean
  /** 全局快捷键（小写，如 ctrl+alt+n） */
  hotkeyInsert?: string
  hotkeyMini?: string
  /** 启用快捷键绑定（关掉就不注册「插入姓名」热键） */
  hotkeyBind?: boolean
  /** 证件表格对齐：center / left / right */
  docAlign?: string
  /** 生成后姓名标题套的键（发给 WPS/Word） */
  titleKeyName?: string
  /** 生成后证件名标题套的键 */
  titleKeyCert?: string
  /**
   * 启动后默认打开哪个界面（设置 › 应用管理 里选）：
   * 11 个功能模块 id 之一，见 lib/modules.ts
   */
  startView?: string
  /** 接着上次关掉时的界面；开着时 startView 只做兜底 */
  rememberView?: boolean
  /** 上次关掉时停在哪个界面，取值同 startView */
  lastView?: string
  /** 功能模块在导航里的顺序（模块 id） */
  appOrder?: string[]
  /** 被隐藏的模块 id */
  appHidden?: string[]
  /** 模块 → 属于第几组（0 起算） */
  appGroups?: Record<string, number>
  /** 每组的背景方案 id；长度决定有几个分组 */
  groupStyles?: string[]
  /** 人员名单表格的列顺序（列 id，见 lib/listColumns.ts） */
  listColumns?: string[]
  /** 人员名单表格里被隐藏的列 id（姓名列锁死，不在里面） */
  listHidden?: string[]
  /** 常驻后台：关掉主窗时缩到托盘，而不是退出 */
  runInBackground?: boolean
  /** 唤出主界面的全局快捷键（空 = 不启用） */
  hotkeyMain?: string
  /** 呼出 / 收起换行替换小窗的全局快捷键（空 = 不启用） */
  hotkeyNewline?: string
  /** 开机自动启动 */
  autoStart?: boolean
  window?: { x: number; y: number; w: number; h: number } | null
}

export type AppInfo = { version: string; dataRoot: string; portable: boolean }

export type AppErr = { code: string; message: string }

export type ImageData = { dataUrl: string; width: number; height: number }

/**
 * 侧栏筛选项的键。固定的只有 all（全部人员，永远在）与 missing / issue，
 * 「有/无某证件」用 `has:类型` / `none:类型` 动态生成，所以不再是联合类型。
 */
export type FilterKey = string

/** 侧栏一个筛选项（由主界面按设置算好后传给侧栏） */
export type SideFilter = { key: FilterKey; label: string; tone?: string; hint?: string }

/** 顶部一条统计；带 filter 的点得动（点它就切到那个筛选） */
export type SideStat = {
  key: string
  label: string
  value: number
  filter?: FilterKey
  warn?: boolean
}

export type ToastItem = { id: number; text: string; kind: 'ok' | 'bad' | 'info' }

/* ------------------------------ 证件汇编 ------------------------------ */

export type CertType = { name: string }

export type MappingRule = { from: string; fromText: string; layout: 'row' | 'column' }

export type CardgenBootstrap = {
  types: CertType[]
  mapping: MappingRule[]
  discovered: CertType[]
  exportDir: string
}

export type MissingRow = { dirName: string; name: string; have: number; missing: string[] }

export type GenResult = {
  path: string
  people: number
  images: number
  skipped: string[]
  note: string
}

export type GenOpts = {
  pageBreak: boolean
  hideName: boolean
  fillCell: boolean
  /** 汉字不使用大纲格式：不挂 Heading 样式，导航窗格里不出现姓名 */
  noOutline?: boolean
  /** 隐藏人名后的间距：tiny（留 1pt 空段，防相邻表格合并）/ none */
  gapMode?: 'tiny' | 'none'
}

/* ------------------------------ 材料归位 ------------------------------ */

export type IntakeItem = {
  src: string
  fileName: string
  personDir: string
  personName: string
  certType: string
  targetName: string
  conflict: boolean
  /** 目标目录里还没有这个人的文件夹（执行前要问建不建） */
  needsDir: boolean
  /** 名单里查无此人，但文件名带「姓名+身份证号」，建文件夹等于新增一个人 */
  newPerson: boolean
  note: string
}

export type IntakeReport = { done: number; skipped: number; failed: string[] }
