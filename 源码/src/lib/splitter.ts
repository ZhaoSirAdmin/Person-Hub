/**
 * 分列的纯文本处理 + 预设/工作状态类型（照 V1.0 splitterPresets.ts / ColumnSplitter.tsx）。
 *
 * 分列规则：
 *   - 分隔符里的每个字符都是一个分隔符，如填 `+-` 就按 `+` 或 `-` 切；
 *   - 行中间的空单元格保留，否则字段为空时整行会左移、和上下行串列；
 *   - 行尾分隔符产生的空列去掉；整行都是分隔符的不算记录；
 *   - 「合并连续分隔符」勾上时，多个连续分隔符只算一个（适合空格对齐的文本）。
 */

export type SplitterReplaceRule = { from: string; to: string }

export type SplitterPreset = {
  delimiter: string
  merge: boolean
  replace?: SplitterReplaceRule[]
  replaceOn?: boolean
}
export type SplitterPresets = Record<string, SplitterPreset>

/** 上一次的页面状态（两个勾选 + 替换规则），跟预设无关 */
export type SplitterWorkState = {
  merge: boolean
  replaceOn: boolean
  rules: SplitterReplaceRule[]
}

function escapeRegExp(ch: string): string {
  return ch.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/** 把分隔符里的不可见字符说人话，便于确认到底填了什么 */
export function describeDelimiter(delimiter: string): string {
  return Array.from(delimiter)
    .map((ch) => {
      if (ch === '\t') return '制表符'
      if (ch === ' ') return '空格'
      if (ch === '\u3000') return '全角空格'
      if (ch === '\n') return '换行'
      return ch
    })
    .join('、')
}

export function splitLines(text: string, delimiter: string, mergeConsecutive = false): string[][] {
  if (!delimiter) return []
  // 用 Array.from 而不是 split('')：避免把 emoji 之类的代理对拆成两半
  const chars = Array.from(delimiter).map(escapeRegExp)
  const pattern = mergeConsecutive
    ? new RegExp(`(?:${chars.join('|')})+`)
    : new RegExp(chars.join('|'))

  const data: string[][] = []
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    const cells = line.split(pattern).map((c) => c.trim())
    // 只去掉行尾的空列（末尾分隔符造成的）；中间的空列必须留着
    while (cells.length > 0 && cells[cells.length - 1] === '') cells.pop()
    if (cells.length === 0) continue // 整行都是分隔符，不算一条记录
    data.push(cells)
  }
  return data
}

/** 拆分之后再动每个单元格：把 from 换成 to（from 支持多个字符，留空的规则跳过） */
export function replaceCells(rows: string[][], rules: SplitterReplaceRule[]): string[][] {
  const active = rules.filter((r) => r.from !== '')
  if (active.length === 0) return rows
  return rows.map((row) =>
    row.map((cell) => {
      let out = cell
      for (const rule of active) {
        if (out.includes(rule.from)) out = out.split(rule.from).join(rule.to)
      }
      return out
    })
  )
}

/** 预设里存的替换规则；没有就回到默认那条「. → -」，省得界面上一片空 */
export function rulesOf(list?: SplitterReplaceRule[]): SplitterReplaceRule[] {
  if (list && list.length > 0) return list.map((r) => ({ ...r }))
  return [{ from: '.', to: '-' }]
}

function normalizeRules(raw: unknown): SplitterReplaceRule[] {
  if (!Array.isArray(raw)) return []
  const out: SplitterReplaceRule[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const rec = item as Record<string, unknown>
    // from 为空的规则没有意义（界面上也存不进去），读配置时直接丢掉
    if (typeof rec.from !== 'string' || rec.from === '') continue
    out.push({ from: rec.from, to: typeof rec.to === 'string' ? rec.to : '' })
  }
  return out
}

/** 读工作状态要原样保留界面上的空行规则，所以不用 normalizeRules（它会丢掉 from 为空的） */
export function coerceWorkRules(raw: unknown): SplitterReplaceRule[] {
  if (!Array.isArray(raw)) return []
  const out: SplitterReplaceRule[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const rec = item as Record<string, unknown>
    out.push({
      from: typeof rec.from === 'string' ? rec.from : '',
      to: typeof rec.to === 'string' ? rec.to : '',
    })
  }
  return out
}

export function normalizeSplitterPresets(raw: unknown): SplitterPresets {
  const out: SplitterPresets = {}
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return out
  for (const [name, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!value || typeof value !== 'object') continue
    const rec = value as Record<string, unknown>
    if (typeof rec.delimiter !== 'string') continue
    out[name] = {
      delimiter: rec.delimiter,
      merge: rec.merge === true,
      replace: normalizeRules(rec.replace),
      replaceOn: rec.replaceOn === true,
    }
  }
  return out
}

/** 两份预设的设置是否一样（用来判断要不要提示覆盖） */
export function sameSplitterContent(a: SplitterPreset, b: SplitterPreset): boolean {
  if (a.delimiter !== b.delimiter || a.merge !== b.merge) return false
  if ((a.replaceOn === true) !== (b.replaceOn === true)) return false
  const ra = a.replace ?? []
  const rb = b.replace ?? []
  if (ra.length !== rb.length) return false
  return ra.every((r, i) => r.from === rb[i]!.from && r.to === rb[i]!.to)
}

/** 读工作状态（后端返回的 work 对象） */
export function coerceWorkState(raw: unknown): SplitterWorkState | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null
  const rec = raw as Record<string, unknown>
  return {
    merge: rec.merge === true,
    replaceOn: rec.on === true,
    rules: coerceWorkRules(rec.rules),
  }
}

/** 存工作状态的形状（字段名沿用 V1.0：merge / on / rules） */
export function workStateToJson(state: SplitterWorkState) {
  return { merge: state.merge, on: state.replaceOn, rules: state.rules }
}
