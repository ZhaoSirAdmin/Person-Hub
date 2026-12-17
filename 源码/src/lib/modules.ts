/**
 * 功能模块清单与分组（照 V1.0 的「应用管理」）。
 *
 * 侧栏「功能模块」按分组显示，每组可以选一套背景方案；模块的先后、隐藏、归组
 * 都存在 settings.json（appOrder / appHidden / appGroups / groupStyles）里，
 * 在设置 › 应用管理 里改。
 *
 * 这里只管「模块叫什么、默认在哪一组、有哪些背景可选」，真正的顺序和归组以设置为准。
 */

export type ModuleId =
  | 'gen'
  | 'sequence'
  | 'list'
  | 'reverse'
  | 'scan'
  | 'folder'
  | 'outline'
  | 'sheets'
  | 'compare'
  | 'split'
  | 'newline'

export interface ModuleDef {
  id: ModuleId
  label: string
  hint: string
  /** 默认归到第几组（0 起算） */
  group: number
}

/** 全部模块，默认顺序就是导航里的顺序 */
export const MODULES: ModuleDef[] = [
  { id: 'gen', label: '证件处理', hint: '选类型 → 定映射 → 出 Word', group: 0 },
  { id: 'sequence', label: '照片分类', hint: '把一堆照片按序号分给各人', group: 0 },
  { id: 'list', label: '人员名单', hint: '看名单、筛选、补证件', group: 0 },
  { id: 'reverse', label: '反向匹配', hint: '从文件名反查这个人是谁，放回他的文件夹', group: 0 },
  { id: 'scan', label: '文件扫描', hint: '递归列出文件夹里的所有东西，可导出 Excel', group: 1 },
  { id: 'folder', label: '文件夹创建', hint: '照 Excel 或缩进树批量建目录', group: 1 },
  { id: 'outline', label: '大纲读取', hint: '读 Word / PDF 的标题层级和书签', group: 1 },
  { id: 'sheets', label: '表名读取', hint: '列出工作簿里所有工作表的名字', group: 1 },
  { id: 'compare', label: '列对比', hint: '两个 Excel 的某一列做差集 / 交集', group: 1 },
  { id: 'split', label: '分列', hint: '把一列按分隔符拆成多列', group: 1 },
  { id: 'newline', label: '换行替换', hint: '批量替换单元格里的换行符', group: 1 },
]

export const MODULE_IDS: ModuleId[] = MODULES.map((m) => m.id)

export function moduleDef(id: string): ModuleDef | undefined {
  return MODULES.find((m) => m.id === id)
}

export function isModuleId(id: unknown): id is ModuleId {
  return typeof id === 'string' && MODULE_IDS.includes(id as ModuleId)
}

/* ------------------------------ 分组背景 ------------------------------ */

export interface GroupStyleDef {
  id: string
  label: string
  /** 分组色；null = 不染色（保持侧栏原样） */
  hue: string | null
}

export const MAX_NAV_GROUPS = 6

export const GROUP_STYLES: GroupStyleDef[] = [
  { id: 'accent', label: '主题强调色', hue: 'var(--accent)' },
  { id: 'sky', label: '天蓝', hue: '#4c8df6' },
  { id: 'teal', label: '青碧', hue: '#2fb3a8' },
  { id: 'emerald', label: '松绿', hue: '#3fae72' },
  { id: 'amber', label: '琥珀', hue: '#d9962f' },
  { id: 'violet', label: '紫罗兰', hue: '#9b74ef' },
  { id: 'rose', label: '玫瑰', hue: '#e0658a' },
  { id: 'slate', label: '岩石灰', hue: '#8a8f9c' },
  { id: 'theme', label: '无背景', hue: null },
]

export const DEFAULT_GROUP_STYLES = ['accent', 'slate']

export function groupStyleDef(id: string): GroupStyleDef {
  return GROUP_STYLES.find((d) => d.id === id) ?? GROUP_STYLES[0]!
}

/** 新增分组时挑一个还没用过的背景 */
export function nextUnusedGroupStyle(styles: readonly string[]): string {
  const used = new Set(styles)
  return GROUP_STYLES.find((d) => !used.has(d.id))?.id ?? 'theme'
}

/**
 * 归一化分组背景列表，长度即分组数。
 * 空表回默认两组；坏值用「无背景」顶位（不丢下标，避免模块归组错位）；上限 MAX_NAV_GROUPS。
 */
export function normalizeGroupStyles(styles: readonly unknown[] | null | undefined): string[] {
  if (!styles || styles.length === 0) return [...DEFAULT_GROUP_STYLES]
  const out: string[] = []
  for (const raw of styles) {
    if (out.length >= MAX_NAV_GROUPS) break
    const id = String(raw ?? '').trim().toLowerCase()
    out.push(GROUP_STYLES.some((d) => d.id === id) ? id : 'theme')
  }
  return out.length ? out : [...DEFAULT_GROUP_STYLES]
}

/** 模块默认归组 */
export function defaultAppGroups(): Record<string, number> {
  const out: Record<string, number> = {}
  for (const m of MODULES) out[m.id] = m.group
  return out
}

/**
 * 归一化模块归组：越界的夹回 [0, 组数-1]，缺的按默认补。
 */
export function normalizeAppGroups(
  raw: Record<string, unknown> | null | undefined,
  groupCount: number
): Record<string, number> {
  const n = Math.max(1, groupCount)
  const out = defaultAppGroups()
  for (const m of MODULES) {
    const v = Number(raw?.[m.id])
    if (Number.isInteger(v) && v >= 0 && v < n) out[m.id] = v
    else out[m.id] = Math.min(out[m.id] ?? 0, n - 1)
  }
  return out
}

/**
 * 归一化模块顺序：只留认识的 id、去重，漏掉的按默认顺序补到末尾。
 */
export function normalizeAppOrder(raw: readonly unknown[] | null | undefined): ModuleId[] {
  const out: ModuleId[] = []
  for (const r of raw ?? []) {
    if (isModuleId(r) && !out.includes(r)) out.push(r)
  }
  for (const id of MODULE_IDS) if (!out.includes(id)) out.push(id)
  return out
}

export interface NavBlock {
  group: number
  style: GroupStyleDef
  modules: ModuleDef[]
}

/**
 * 切块：分组顺序固定（分组一在最上），组内保持 appOrder 顺序。
 * 只返回有模块的分组——空分组在导航里不占地方。
 */
export function buildNavBlocks(
  order: readonly string[],
  groups: Record<string, number>,
  styles: readonly string[],
  hidden: readonly string[]
): NavBlock[] {
  const count = Math.max(1, styles.length)
  const hiddenSet = new Set(hidden)
  const visible = order.filter((id) => !hiddenSet.has(id) && moduleDef(id))
  const blocks: NavBlock[] = []
  for (let g = 0; g < count; g++) {
    const ids = visible.filter((id) => (groups[id] ?? 0) === g)
    if (ids.length === 0) continue
    blocks.push({
      group: g,
      style: groupStyleDef(styles[g] ?? 'theme'),
      modules: ids.map((id) => moduleDef(id)!),
    })
  }
  // 归组越界的（正常不会出现）兜到最后一组，别把模块弄丢
  const placed = new Set<string>(blocks.flatMap((b) => b.modules.map((m) => m.id)))
  const rest = visible.filter((id) => !placed.has(id))
  if (rest.length > 0) {
    const tail = blocks[blocks.length - 1]
    const defs = rest.map((id) => moduleDef(id)!)
    if (tail) tail.modules.push(...defs)
    else blocks.push({ group: 0, style: groupStyleDef(styles[0] ?? 'theme'), modules: defs })
  }
  return blocks
}
