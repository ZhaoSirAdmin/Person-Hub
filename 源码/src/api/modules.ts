/**
 * 工具模块的后端调用（照 V1.0 移植的七个：文件扫描 / 文件夹创建 / 大纲读取 /
 * 表名读取 / 列对比 / 分列 / 换行替换）。
 *
 * 一律走 `call`（桌面端 invoke，共享页 HTTP 转发）。共享页那边后端 `share::classify`
 * 只放行「看 + 生成」，这些命令默认就被挡住，这里不用额外判断。
 */
import { call } from './client'

/* ------------------------------ 文件扫描 ------------------------------ */

export type ScanItem = {
  level: number
  name: string
  path: string
  type: 'folder' | 'file'
}

export const scanFiles = (path: string) => call<ScanItem[]>('scan_files', { path })

/** 存到指定目录（重名自动加序号），返回最终路径 */
export const exportScanXlsx = (dir: string, items: ScanItem[]) =>
  call<string>('export_scan_xlsx', { dir, items })

/* ------------------------------ 读表（列对比 / 分列 / 换行替换共用） ------------------------------ */

export type SheetTable = {
  sheet: string
  sheets: string[]
  rows: string[][]
}

/** 读一个工作表全部内容（按文本）；sheet 为空读第一个 */
export const readSheetTable = (path: string, sheet?: string) =>
  call<SheetTable>('read_sheet_table', { path, sheet: sheet ?? null })

/* ------------------------------ 表名读取 ------------------------------ */

export type SheetNamesResult = { results: string[]; shown: string; tsv: string }

export const readSheetNames = (path: string) =>
  call<SheetNamesResult>('read_sheet_names', { path })

export const exportSheetNamesXlsx = (dir: string, results: string[]) =>
  call<string>('export_sheet_names_xlsx', { dir, results })

/* ------------------------------ 大纲读取 ------------------------------ */

export type OutlineItem = { level: number; serial: string; title: string }

export type OutlineResult = { results: OutlineItem[]; shown: string; tsv: string }

export const readOutline = (path: string) => call<OutlineResult>('read_outline', { path })

export const exportOutlineXlsx = (dir: string, results: OutlineItem[]) =>
  call<string>('export_outline_xlsx', { dir, results })

/* ------------------------------ 文件夹创建 ------------------------------ */

/** Excel 方式：A 列=1 级 → B 列=2 级…，从 startRow 行开始读 */
export const readFolderExcel = (path: string, startRow: number) =>
  call<string[][]>('read_folder_excel', { path, startRow })

export type TreeFileRow = { level: string; name: string }

export type TreeFileData = {
  singleText: string | null
  rows: TreeFileRow[]
  skipped: number
}

export const readTreeXlsx = (path: string) => call<TreeFileData>('read_tree_xlsx', { path })

export const exportTreeXlsx = (path: string, rows: { level: number; name: string }[]) =>
  call<void>('export_tree_xlsx', { path, rows })

export type FolderOutcome = { ok: boolean; message: string; lines: string[] }

export const createFolders = (
  baseFolder: string,
  structure: string[][],
  dryRun: boolean
) => call<FolderOutcome>('create_folders', { baseFolder, structure, dryRun })

export const loadFolderTemplates = () =>
  call<Record<string, string>>('load_folder_templates')

export const saveFolderTemplates = (templates: Record<string, string>) =>
  call<void>('save_folder_templates', { templates })

/* ------------------------------ 通用导出 ------------------------------ */

/** 多列表格（分列结果等）→ xlsx */
export const exportTableXlsx = (
  path: string,
  sheetName: string,
  header: string[],
  rows: string[][]
) => call<void>('export_table_xlsx', { path, sheetName, header, rows })

/** 单列表格（列对比结果等）→ xlsx */
export const exportRowsXlsx = (
  path: string,
  sheetName: string,
  header: string,
  rows: string[]
) => call<void>('export_rows_xlsx', { path, sheetName, header, rows })

/* ------------------------------ 换行替换预设 ------------------------------ */

export type NewlineRule = { find: string; replace: string; mode?: 'text' | 'regex' }

/** 预设值：旧版是字符串（只记「替换为」的内容），新版是整组规则 */
export type NewlinePreset = string | NewlineRule[]

export const getNewlinePresets = () =>
  call<Record<string, NewlinePreset>>('get_newline_presets')

export const saveNewlinePresets = (presets: Record<string, NewlinePreset>) =>
  call<void>('save_newline_presets', { presets })

export const exportNewlinePresets = (
  path: string,
  presets: Record<string, NewlinePreset>
) => call<void>('export_newline_presets', { path, presets })

export const importNewlinePresets = (path: string) =>
  call<Record<string, NewlinePreset>>('import_newline_presets', { path })

/** 换行替换：固定默认预设名（空 = 没固定） */
export const getNewlineDefault = () => call<string>('get_newline_default')
export const saveNewlineDefault = (name: string) =>
  call<void>('save_newline_default', { name })

/* ------------------------------ 列对比（Excel 列，照 V1.0） ------------------------------ */

export type ColumnOption = { index: number; label: string }

/** 读第一个工作表首行，生成列下拉（有表头 → 「1: 姓名」，没表头 → 「列1」） */
export const readExcelColumns = (path: string) =>
  call<ColumnOption[]>('read_excel_columns', { path })

/** 读指定列（0 基）从第 2 行起的非空值 */
export const readExcelColumn = (path: string, index: number) =>
  call<string[]>('read_excel_column', { path, index })

/* ------------------------------ 分列：预设 + 上次勾选状态 ------------------------------ */

export type SplitterStateRaw = {
  presets: Record<string, unknown>
  defaultName: string
  work: unknown
  ok: boolean
}

export const getSplitterState = () => call<SplitterStateRaw>('get_splitter_state')

export const saveSplitterPresets = (presets: Record<string, unknown>, defaultName: string) =>
  call<void>('save_splitter_presets', { presets, defaultName })

export const saveSplitterWork = (work: unknown) => call<void>('save_splitter_work', { work })

/* ------------------------------ 工具小窗（照 V1.0 桌面小窗 / 模块小窗） ------------------------------ */

/** 打开「换行替换 / 分列」桌面小窗并切到对应工具 */
export const openToolsMini = (module: 'newline' | 'splitter') =>
  call<void>('open_tools_mini', { module })

/** 呼出 / 收起桌面小窗（设置里测试热键 / 按钮用） */
export const toggleToolsMini = () => call<void>('toggle_tools_mini')

export const hideToolsMini = () => call<void>('hide_tools_mini')

/** 打开列对比独立小窗 */
export const openCompareMini = () => call<void>('open_compare_mini')

export const hideCompareMini = () => call<void>('hide_compare_mini')
