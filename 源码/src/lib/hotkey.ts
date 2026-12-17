/**
 * 把 KeyboardEvent 转成全局热键插件和 Windows SendInput 都认识的键位串。
 * 用 e.code 而不是 e.key 认主键：Shift+= 会存成 shift+equal，不会被 '+' 分隔符拆坏。
 */
const CODE_KEYS: Record<string, string> = {
  Backquote: 'backquote',
  Backslash: 'backslash',
  BracketLeft: 'bracketleft',
  BracketRight: 'bracketright',
  Comma: 'comma',
  Equal: 'equal',
  Minus: 'minus',
  Period: 'period',
  Quote: 'quote',
  Semicolon: 'semicolon',
  Slash: 'slash',
  IntlBackslash: 'backslash',
  Backspace: 'backspace',
  CapsLock: 'capslock',
  Enter: 'enter',
  Space: 'space',
  Tab: 'tab',
  Delete: 'delete',
  End: 'end',
  Home: 'home',
  Insert: 'insert',
  PageDown: 'pagedown',
  PageUp: 'pageup',
  PrintScreen: 'printscreen',
  ScrollLock: 'scrolllock',
  Pause: 'pause',
  ArrowDown: 'arrowdown',
  ArrowLeft: 'arrowleft',
  ArrowRight: 'arrowright',
  ArrowUp: 'arrowup',
  NumLock: 'numlock',
  Numpad0: 'numpad0',
  Numpad1: 'numpad1',
  Numpad2: 'numpad2',
  Numpad3: 'numpad3',
  Numpad4: 'numpad4',
  Numpad5: 'numpad5',
  Numpad6: 'numpad6',
  Numpad7: 'numpad7',
  Numpad8: 'numpad8',
  Numpad9: 'numpad9',
  NumpadAdd: 'numpadadd',
  NumpadDecimal: 'numpaddecimal',
  NumpadDivide: 'numpaddivide',
  NumpadEnter: 'numpadenter',
  NumpadEqual: 'numpadequal',
  NumpadMultiply: 'numpadmultiply',
  NumpadSubtract: 'numpadsubtract',
}

const SHIFTED_KEYS: Record<string, string> = {
  '~': 'backquote',
  '!': 'digit1',
  '@': 'digit2',
  '#': 'digit3',
  '$': 'digit4',
  '%': 'digit5',
  '^': 'digit6',
  '&': 'digit7',
  '*': 'digit8',
  '(': 'digit9',
  ')': 'digit0',
  '_': 'minus',
  '+': 'equal',
  '{': 'bracketleft',
  '}': 'bracketright',
  '|': 'backslash',
  ':': 'semicolon',
  '"': 'quote',
  '<': 'comma',
  '>': 'period',
  '?': 'slash',
}

function mainKey(e: KeyboardEvent): string {
  if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3).toLowerCase()
  if (/^Digit[0-9]$/.test(e.code)) return e.code.toLowerCase()
  if (/^F(?:[1-9]|1[0-9]|2[0-4])$/.test(e.code)) return e.code.toLowerCase()
  if (CODE_KEYS[e.code]) return CODE_KEYS[e.code]

  // 老 WebView 没有 code 时兜底； shifted 标点还原到物理主键。
  const key = e.key === ' ' ? 'space' : e.key.toLowerCase()
  if (/^[a-z0-9]$/.test(key) || /^f(?:[1-9]|1[0-9]|2[0-4])$/.test(key)) return key
  return SHIFTED_KEYS[key] ?? ''
}

/** null = 还只是修饰键，或这个键没有可用的虚拟键码；调用方继续等待下一次按键。 */
export function comboFromEvent(e: KeyboardEvent, allowMeta = false): string | null {
  const raw = e.key.toLowerCase()
  if (['control', 'alt', 'shift', 'meta', 'os'].includes(raw)) return null
  if (e.metaKey && !allowMeta) return null
  const main = mainKey(e)
  if (!main) return null

  const parts: string[] = []
  if (e.ctrlKey) parts.push('ctrl')
  if (e.altKey) parts.push('alt')
  if (e.shiftKey) parts.push('shift')
  // 全局热键插件认 super，不认浏览器事件里的 meta。
  if (e.metaKey) parts.push('super')
  parts.push(main)
  return parts.join('+')
}

/**
 * 键位串显示成人话：alt+digit4 → Alt+4、ctrl+shift+n → Ctrl+Shift+N。
 * 录键用 e.code 存的是 digit4 这种物理键名（后端 SendInput 认它），
 * 界面上不该让用户看到「Digit4」；小键盘、F 键、其它键名照旧首字母大写。
 */
export function prettyCombo(key: string): string {
  return key
    .split('+')
    .filter(Boolean)
    .map((p) => {
      const low = p.toLowerCase()
      if (/^digit\d$/.test(low)) return low.slice(5)
      if (low.length === 1) return low.toUpperCase()
      return low.charAt(0).toUpperCase() + low.slice(1)
    })
    .join('+')
}
