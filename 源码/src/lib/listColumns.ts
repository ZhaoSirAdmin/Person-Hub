/**
 * 人员名单表格的列：显示顺序、显示哪些、能不能隐藏。
 *
 * 以前表头是写死的五行（姓名 / 证件 / 身份证号 / 更新 / 操作），想少看一列只能改代码。
 * 现在把「有哪些列」和「当前怎么排、藏了哪些」分开：
 *   - LIST_COLUMNS 是列的定义（名字、说明、宽度、能不能排序、能不能隐藏），代码里定死；
 *   - 顺序和隐藏存在 settings.json 的 listColumns / listHidden 里，在
 *     设置 › 人员名单 › 列表列 里改。
 *
 * 姓名是行标识，锁死必显；其余的都可以隐藏或调顺序。
 */

export type ListColumnId =
  | 'name'
  | 'certs'
  | 'certCount'
  | 'certTypes'
  | 'idCard'
  | 'dirName'
  | 'updated'
  | 'actions'

/** 表头点了能排序的三列（排序逻辑在主界面，值和 sortKey 一致） */
export type ListSortKey = 'name' | 'certs' | 'updated'

export interface ListColumnDef {
  id: ListColumnId
  label: string
  hint: string
  /** grid 轨道宽度（直接拼进 grid-template-columns） */
  track: string
  /** 这一列最窄多少像素（算整表最小宽度用，窗口窄了横向滚而不是压扁） */
  min: number
  /** 不允许隐藏（姓名是行标识，藏了整行认不出是谁） */
  locked?: boolean
  /** 表头可点排序 */
  sort?: ListSortKey
}

export const LIST_COLUMNS: ListColumnDef[] = [
  {
    id: 'name',
    label: '姓名',
    hint: '人员姓名，异常 / 缺件标记也挂在这里；行标识，不能隐藏',
    track: 'minmax(88px, 0.5fr)',
    min: 88,
    locked: true,
    sort: 'name',
  },
  {
    id: 'certs',
    label: '证件',
    hint: '数量 + 证件清单合在一格，带行内复制按钮',
    track: 'minmax(200px, 2.3fr)',
    min: 200,
    sort: 'certs',
  },
  {
    id: 'certCount',
    label: '证件数量',
    hint: '只显示这个人有几张证件',
    track: '72px',
    min: 72,
  },
  {
    id: 'certTypes',
    label: '证件清单',
    hint: '只显示证件类型名，不带数量',
    track: 'minmax(160px, 1.6fr)',
    min: 160,
  },
  {
    id: 'idCard',
    label: '身份证号',
    hint: '按「身份证号打码」的设置显示',
    track: '168px',
    min: 168,
  },
  {
    id: 'dirName',
    label: '文件夹名',
    hint: '名单目录里那个文件夹的名字（姓名+身份证号）',
    track: 'minmax(150px, 1.2fr)',
    min: 150,
  },
  {
    id: 'updated',
    label: '更新',
    hint: '这个人的文件夹最近一次改动的日期',
    track: '84px',
    min: 84,
    sort: 'updated',
  },
  {
    id: 'actions',
    label: '操作',
    hint: '编辑 / 删除两个按钮',
    track: '72px',
    min: 72,
  },
]

export const LIST_COLUMN_IDS: ListColumnId[] = LIST_COLUMNS.map((c) => c.id)

/** 默认顺序：原来的五列在前，多出来的三列排在后面（默认藏着） */
export const DEFAULT_LIST_COLUMNS: ListColumnId[] = [
  'name',
  'certs',
  'idCard',
  'updated',
  'actions',
  'certCount',
  'certTypes',
  'dirName',
]

export const DEFAULT_LIST_HIDDEN: ListColumnId[] = ['certCount', 'certTypes', 'dirName']

export function isListColumnId(v: unknown): v is ListColumnId {
  return typeof v === 'string' && LIST_COLUMN_IDS.includes(v as ListColumnId)
}

export function listColumnDef(id: string): ListColumnDef | undefined {
  return LIST_COLUMNS.find((c) => c.id === id)
}

/** 归一化顺序：只留认识的 id、去重，漏掉的按默认顺序补到末尾 */
export function normalizeListColumns(raw: readonly unknown[] | null | undefined): ListColumnId[] {
  const out: ListColumnId[] = []
  for (const r of raw ?? []) {
    if (isListColumnId(r) && !out.includes(r)) out.push(r)
  }
  for (const id of DEFAULT_LIST_COLUMNS) if (!out.includes(id)) out.push(id)
  return out
}

/**
 * 归一化隐藏列表：只留认识的 id；锁死的列（姓名）永远不在里面。
 * 没配过（null / undefined）→ 用默认隐藏（多出来的三列先藏着，保持原来的五列样子）；
 * 显式传空数组 = 用户全打开了，就返回空。
 */
export function normalizeListHidden(raw: readonly unknown[] | null | undefined): ListColumnId[] {
  if (raw == null) return [...DEFAULT_LIST_HIDDEN]
  const out: ListColumnId[] = []
  for (const r of raw ?? []) {
    if (!isListColumnId(r) || out.includes(r)) continue
    if (listColumnDef(r)?.locked) continue
    out.push(r)
  }
  return out
}

/** 当前真正要画的列：按顺序过滤掉隐藏的 */
export function visibleListColumns(
  order: readonly unknown[] | null | undefined,
  hidden: readonly unknown[] | null | undefined
): ListColumnDef[] {
  const hide = new Set(normalizeListHidden(hidden))
  return normalizeListColumns(order)
    .filter((id) => !hide.has(id))
    .map((id) => listColumnDef(id)!)
}

/** 整表最小宽度：各列最窄值 + 列间距 + 左右内边距 */
export function listMinWidth(cols: readonly ListColumnDef[], gap = 10, pad = 20): number {
  return cols.reduce((n, c) => n + c.min, 0) + gap * Math.max(0, cols.length - 1) + pad
}
