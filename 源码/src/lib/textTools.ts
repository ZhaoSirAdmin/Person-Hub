/**
 * 换行替换的文本处理核心（照 V1.0 NewlineReplacer.tsx 逐条搬过来）。
 *
 * 规则是一组「查找 → 替换」，从上到下依次执行：
 *   - 查找留空或填 ^p / \p / ^n 都表示换行符（大小写不敏感）；
 *   - 替换留空表示删除，填 ^p / \p / ^n 表示换行符；
 *   - 每条规则可切普通文本 / 正则（正则替换里能用 $1 $2 引用括号）；
 *   - 「转义」开着时 \n \r \t \v \f \0 \\ 会还原成真实字符；
 *   - 「去重」= 去掉连续重复的行（并去掉空行）。
 * 页面和桌面小窗共用这一份，行为保证一致。
 */

export const NEWLINE_CHARS = ['\r\n', '\n', '\r', '\u2028', '\u2029', '\v', '\f']

const ESCAPES: Record<string, string> = {
  n: '\n',
  r: '\r',
  t: '\t',
  v: '\v',
  f: '\f',
  '0': '\0',
  '\\': '\\',
}

function escapeRegExp(ch: string): string {
  return ch.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/** 把 \n \t \r \\ \0 之类还原成真实字符；其他 \x 原样保留。 */
export function unescapeText(text: string): string {
  if (!text) return text
  let out = ''
  let i = 0
  while (i < text.length) {
    const ch = text[i]!
    if (ch === '\\' && i + 1 < text.length) {
      const next = text[i + 1]!
      if (next in ESCAPES) {
        out += ESCAPES[next]
        i += 2
        continue
      }
    }
    out += ch
    i += 1
  }
  return out
}

/** 查找侧：留空，或 ^p / \p / ^n（大小写不敏感）都表示换行符；只输入空格时按字面空格处理 */
export function isNewlineFindToken(text: string): boolean {
  const t = (text ?? '').trim().toLowerCase()
  if (t === '^p' || t === '\\p' || t === '^n') return true
  return (text ?? '') === ''
}

/** 替换侧：只有 ^p / \p / ^n 表示换行符；留空表示删除 */
export function isNewlineReplaceToken(text: string): boolean {
  const t = (text ?? '').trim().toLowerCase()
  return t === '^p' || t === '\\p' || t === '^n'
}

/** 规则的匹配方式：text = 纯文本字面替换；regex = 正则（替换里可用 $1 $2 引用捕获组） */
export type RuleMode = 'text' | 'regex'
export type ReplaceRule = {
  id: string
  find: string
  replace: string
  mode: RuleMode
}
export type StoredRule = { find: string; replace: string; mode?: RuleMode }
export type PresetValue = string | StoredRule[]
export type Presets = Record<string, PresetValue>

let ruleSeq = 0

export function newRule(find = '', replace = '', mode: RuleMode = 'text'): ReplaceRule {
  ruleSeq += 1
  return { id: `rule-${ruleSeq}`, find, replace, mode }
}

export function dedupeLines(text: string): string {
  const lines = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n')
  const kept: string[] = []
  for (const raw of lines) {
    const line = raw.trim()
    if (line && (kept.length === 0 || line !== kept[kept.length - 1])) {
      kept.push(line)
    }
  }
  return kept.join('\n')
}

const NEWLINE_PATTERN = new RegExp(NEWLINE_CHARS.map(escapeRegExp).join('|'), 'g')

function applyRule(
  text: string,
  findText: string,
  replaceText: string,
  useEscape: boolean,
  mode: RuleMode = 'text'
): string {
  // 两边都没填：空规则直接跳过，避免把「留空查找 + 留空替换」误当成删除所有换行
  if (findText === '' && replaceText === '') return text

  const source = useEscape ? unescapeText(findText) : findText
  const target = useEscape ? unescapeText(replaceText) : replaceText

  // 正则模式：查找留空就没法当「换行符」了，直接跳过这条
  if (mode === 'regex') {
    if (!source) return text
    const re = new RegExp(source, 'g') // 写错会抛错，由 doReplaceRules 收集后提示
    return text.replace(re, target)
  }

  if (isNewlineFindToken(findText)) {
    // 换行换换行：保持原样
    if (isNewlineReplaceToken(replaceText)) return text
    return text.replace(NEWLINE_PATTERN, () => target)
  }

  if (!source) return text
  if (isNewlineReplaceToken(replaceText)) {
    return text.split(source).join('\n')
  }
  return text.split(source).join(target)
}

/** 多规则替换核心：去重 → 按规则顺序逐条替换 → 去掉首尾空白 */
export function doReplaceRules(
  inputText: string,
  rules: Array<{ find: string; replace: string; mode?: RuleMode }>,
  deduplicate = false,
  useEscape = true,
  onError?: (message: string) => void
): string {
  if (!inputText) return ''
  let text = deduplicate ? dedupeLines(inputText) : inputText
  rules.forEach((rule, index) => {
    try {
      text = applyRule(text, rule.find, rule.replace, useEscape, rule.mode)
    } catch (e) {
      // 单条正则写错不影响其它规则，把错在第几条报给调用方
      onError?.(`第 ${index + 1} 条规则的正则写错了：${errText(e)}`)
    }
  })
  return text.trim()
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

/** 读取预设：字符串是旧版单内容预设，数组是整组规则，其他类型丢掉 */
export function normalizePresets(raw: unknown): Presets {
  const out: Presets = {}
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return out
  for (const [name, value] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof value === 'string') {
      out[name] = value
      continue
    }
    if (!Array.isArray(value)) continue
    const rules: StoredRule[] = []
    for (const item of value) {
      if (!item || typeof item !== 'object') continue
      const rec = item as Record<string, unknown>
      if (typeof rec.find === 'string' && typeof rec.replace === 'string') {
        rules.push(
          rec.mode === 'regex'
            ? { find: rec.find, replace: rec.replace, mode: 'regex' }
            : { find: rec.find, replace: rec.replace }
        )
      }
    }
    if (rules.length > 0) out[name] = rules
  }
  return out
}

export function ruleMode(rule: { mode?: RuleMode }): RuleMode {
  return rule.mode === 'regex' ? 'regex' : 'text'
}

export function sameRules(a: StoredRule[], b: StoredRule[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (r, i) =>
        r.find === b[i]!.find &&
        r.replace === b[i]!.replace &&
        ruleMode(r) === ruleMode(b[i]!)
    )
  )
}

/** 折叠视图的一行摘要：年 → . ｜ 月 → . ｜ 日 → 删除 */
export function ruleSummary(
  rules: Array<{ find: string; replace: string; mode?: RuleMode }>
): string {
  const show = (text: string, side: 'find' | 'replace'): string => {
    if (side === 'find') {
      if (text === '' || isNewlineFindToken(text)) return '换行'
    } else {
      if (text === '') return '删除'
      if (isNewlineReplaceToken(text)) return '换行'
    }
    if (/^\s+$/.test(text)) {
      if (text === ' ') return '空格'
      if (text === '\t') return '制表符'
      return '空白'
    }
    return text
  }
  const parts = rules
    .filter((rule) => rule.find !== '' || rule.replace !== '')
    .map((rule) => {
      const body = `${show(rule.find, 'find')} → ${show(rule.replace, 'replace')}`
      return rule.mode === 'regex' ? `〔正则〕${body}` : body
    })
  return parts.length > 0 ? parts.join(' ｜ ') : '（空规则）'
}
