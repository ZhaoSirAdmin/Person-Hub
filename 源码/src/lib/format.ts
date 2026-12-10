export function maskIdCard(id: string): string {
  if (!id) return '—'
  if (id.length <= 10) return id
  return `${id.slice(0, 6)}${'*'.repeat(Math.max(4, id.length - 10))}${id.slice(-4)}`
}

export function formatBytes(n: number): string {
  if (!n) return '0 B'
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`
  return `${(n / 1024 / 1024).toFixed(1)} MB`
}

export function formatDate(ms: number): string {
  if (!ms) return '—'
  const d = new Date(ms)
  const p = (x: number) => String(x).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}

export function formatDateTime(ms: number): string {
  if (!ms) return '—'
  const d = new Date(ms)
  const p = (x: number) => String(x).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
}

/** 中文按拼音排（浏览器 ICU 排得对，不需要后端 pinyin 表） */
export function byName(a: { name: string }, b: { name: string }): number {
  return a.name.localeCompare(b.name, 'zh-CN')
}

/** 身份证校验位（前端即时提示，后端仍会再校验一次） */
export function idCardValid(id: string): boolean {
  const s = id.trim().toUpperCase()
  if (s.length === 15) return /^\d{15}$/.test(s)
  if (s.length !== 18) return false
  if (!/^\d{17}[\dX]$/.test(s)) return false
  const weights = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2]
  const map = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2']
  let sum = 0
  for (let i = 0; i < 17; i++) sum += Number(s[i]) * weights[i]
  return map[sum % 11] === s[17]
}

export function idCardBirthday(id: string): string {
  const s = id.trim()
  if (s.length === 18) return `${s.slice(6, 10)}-${s.slice(10, 12)}-${s.slice(12, 14)}`
  if (s.length === 15) return `19${s.slice(6, 8)}-${s.slice(8, 10)}-${s.slice(10, 12)}`
  return '—'
}

export function idCardGender(id: string): string {
  const s = id.trim()
  const d = s.length === 18 ? Number(s[16]) : s.length === 15 ? Number(s[14]) : NaN
  if (Number.isNaN(d)) return '—'
  return d % 2 === 1 ? '男' : '女'
}

export function idCardAge(id: string): string {
  const s = id.trim()
  const y = Number(s.length === 18 ? s.slice(6, 10) : s.length === 15 ? `19${s.slice(6, 8)}` : '')
  if (!y) return '—'
  const age = new Date().getFullYear() - y
  return `${age} 岁`
}
