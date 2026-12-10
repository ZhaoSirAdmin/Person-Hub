/**
 * 只在浏览器里（非 Tauri、且是 dev 模式）使用的内存假后端。
 * 目的：不开 Rust 也能看界面、点流程；打包后的 exe 里不会加载这个文件。
 * 数据全是示例（张三李四 + 假身份证号），不得放真实人员信息。
 */
import type {
  CertType,
  MappingRule,
  Cert,
  ExcelRow,
  ImportReport,
  Person,
  RenamePlanItem,
  RenameReport,
  ScanReport,
  Settings,
} from '../types'

const W = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2]
const M = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2']

function mkId(base17: string): string {
  let sum = 0
  for (let i = 0; i < 17; i++) sum += Number(base17[i]) * W[i]
  return base17 + M[sum % 11]
}

function tone(i: number): string {
  return ['#2a3350', '#3a2f4a', '#22394a', '#3d3340', '#243c3a'][i % 5]
}

function placeholder(label: string, sub: string, t: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="720" height="450" viewBox="0 0 720 450">
<rect width="720" height="450" fill="${t}"/>
<rect x="28" y="28" width="664" height="394" rx="18" fill="none" stroke="#7d84a8" stroke-opacity="0.5" stroke-width="2"/>
<text x="360" y="200" text-anchor="middle" font-family="Microsoft YaHei" font-size="34" fill="#e8eaf6">${label}</text>
<text x="360" y="248" text-anchor="middle" font-family="Microsoft YaHei" font-size="18" fill="#a9aecb">${sub}</text>
<text x="360" y="330" text-anchor="middle" font-family="Microsoft YaHei" font-size="15" fill="#8f95b5">示例图 · 不涉及真实证件</text>
</svg>`
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg)
}

type Raw = [string, string, string[]]

const RAW: Raw[] = [
  ['测试1', '11010119900307000', ['身份证正面', '身份证背面', '保安员证+资格证', '劳动合同1', '劳动合同2']],
  ['测试2', '31010419880715000', ['身份证正面', '身份证背面', '无犯罪证明记录']],
  ['测试3', '13010219950520000', ['身份证正面', '保安员证+资格证', '劳动合同1']],
  ['测试4', '41010519921118000', ['身份证正面', '身份证背面', '电子预防接种证', '消防设施操作员1', '消防设施操作员2']],
  ['测试5', '37010219980123000', ['身份证正面']],
  ['测试6', '51010719930702000', ['身份证正面', '身份证背面', '退伍证', '学历']],
  ['测试7', '32010219960412000', ['身份证正面', '身份证背面', '保安员证+资格证', '劳动合同1', '劳动合同2', '劳动合同3']],
  ['测试8', '42010619901005000', ['身份证正面', '身份证背面', '保安员证+资格证']],
  ['测试9', '12010319971206000', ['身份证正面', '身份证背面', '社保']],
  ['测试10', '61010319890217000', ['身份证正面', '残疾证1', '残疾证2']],
  ['测试11', '22010219990930000', ['身份证正面', '身份证背面', '驾驶证', '本人照片']],
  ['测试12', '50010319940516000', ['身份证正面', '身份证背面', '保安员证+等级证1', '保安员证+等级证2']],
]

let rootDir = 'D:\\示例数据\\名单'
let maskId = true
let seq = 100

function buildPerson(dirName: string, name: string, idCard: string, types: string[], i: number): Person {
  const certs: Cert[] = types.map((t, k) => {
    const ext = k % 4 === 3 ? 'jpg' : 'png'
    const fileName = `${dirName}-${t}.${ext}`
    return {
      fileName,
      certType: t,
      ext,
      size: 24000 + ((i * 7919 + k * 104729) % 380000),
      modified: Date.now() - ((i * 3 + k) % 40) * 86400000,
      path: `${rootDir}\\${dirName}\\${fileName}`,
      previewable: true,
    }
  })
  return decorate({
    dirName,
    name,
    idCard,
    path: `${rootDir}\\${dirName}`,
    certs,
    types: [],
    issues: [],
    missing: [],
    updated: certs.reduce((m, c) => Math.max(m, c.modified), 0),
  })
}

const MUST = ['身份证正面', '身份证背面']

function decorate(p: Person): Person {
  p.types = p.certs.map((c) => c.certType)
  const issues: string[] = []
  if (!/^\d{17}[\dX]$/.test(p.idCard)) issues.push('身份证号位数/校验位不对')
  if (p.dirName !== `${p.name}+${p.idCard}`) issues.push('文件夹名含全角符号或空格')
  if (p.certs.some((c) => !c.fileName.startsWith(`${p.dirName}-`))) {
    issues.push('文件名前缀与文件夹不一致')
  }
  if (p.certs.length === 0) issues.push('空文件夹，一个证件都没有')
  p.missing = MUST.filter((t) => !p.types.includes(t))
  p.issues = issues
  return p
}

let persons: Person[] = RAW.map(([name, base, types], i) => {
  const id = mkId(base)
  // 第三个故意用全角＋，用来演示「规范命名」
  const dirName = i === 2 ? `${name}＋${id}` : `${name}+${id}`
  return buildPerson(dirName, name, id, types, i)
})

function report(): ScanReport {
  const t0 = performance.now()
  return {
    root: rootDir,
    persons: [...persons],
    totalCerts: persons.reduce((n, p) => n + p.certs.length, 0),
    issueCount: persons.filter((p) => p.issues.length > 0).length,
    scannedAt: new Date().toLocaleString('zh-CN', { hour12: false }),
    elapsedMs: Math.max(12, Math.round(performance.now() - t0)),
  }
}

function fail(message: string, code = 'BAD_DATA'): never {
  throw { code, message }
}

function find(dirName: string): Person {
  const p = persons.find((x) => x.dirName === dirName)
  if (!p) fail('人员文件夹不存在', 'NOT_FOUND')
  return p
}

/* ------------------------------ 证件汇编（示例后端） ------------------------------ */

const DEFAULT_CARD_TYPES = [
  '身份证正面', '身份证背面', '保安员证+资格证', '保安员证+等级证',
  '学历', '社保', '劳动合同', '百保盾', '保卫管理员', '救护技能证',
  '退伍证', '消防设施操作员', '学士学位证', '三级保安员证', '驾驶证',
  '建筑物消防员', '计算机操作员', '安检培训合格证正面', '安检培训合格证背面',
  '党员证明材料', '计算机调试员四级1', '计算机调试员四级2', '助理工程师1',
  '助理工程师2', '护照', '健康证', '培训卡', '工作经验证明+安检',
  '救护技能证正面', '救护技能证背面', '应急救援证', '警官转业证书', '本人照片',
  '保安员证+等级证+人力资源', '应急救援证+人力资源', '安检培训合格证',
  '消防设施操作员+人力资源', '企业人力资源管理师', '个人荣誉', '残疾人证',
  '校园保安培训合格证', '无犯罪证明记录', '电子预防接种证',
]

let cardTypes: CertType[] = []
let cardMapping: MappingRule[] = [
  { from: '身份证正面, 身份证背面', fromText: '身份证, 身份证', layout: 'row' },
  { from: '学历, 学士学位证', fromText: '学历证书, 学历证书', layout: 'column' },
]

function ensureCardTypes(): CertType[] {
  if (cardTypes.length) return cardTypes
  cardTypes = DEFAULT_CARD_TYPES.map((name) => ({ name }))
  return cardTypes
}

let settings: Settings = { schemaVersion: 1, rootDir, maskId: maskId, theme: 'night', window: null }

export async function mockCall(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  const a = (args ?? {}) as Record<string, string | boolean | number | ExcelRow[] | RenamePlanItem[]>
  await new Promise((r) => setTimeout(r, 40))

  switch (cmd) {
    case 'check_path':
      return { exists: true, isDir: true }

    case 'scan_root':
      if (!String(a.root || '').includes('名单')) fail('目录不存在，请重新选择', 'NOT_FOUND')
      rootDir = String(a.root)
      return report()

    case 'create_person': {
      const name = String(a.name).trim()
      const id = String(a.idCard).trim().toUpperCase()
      const dirName = `${name}+${id}`
      if (persons.some((p) => p.dirName === dirName)) fail(`「${dirName}」已经存在了`)
      persons.push(buildPerson(dirName, name, id, [], ++seq))
      return dirName
    }

    case 'update_person': {
      const p = find(String(a.dirName))
      const name = String(a.name).trim()
      const id = String(a.idCard).trim().toUpperCase()
      const newDir = `${name}+${id}`
      if (newDir !== p.dirName && persons.some((x) => x.dirName === newDir)) {
        fail(`「${newDir}」已经存在，不能改成这个`)
      }
      const oldDir = p.dirName
      p.certs = p.certs.map((c) => {
        const rest = c.fileName.startsWith(`${oldDir}-`) ? c.fileName.slice(oldDir.length + 1) : c.fileName
        return {
          ...c,
          fileName: `${newDir}-${rest}`,
          path: `${rootDir}\\${newDir}\\${newDir}-${rest}`,
        }
      })
      p.dirName = newDir
      p.name = name
      p.idCard = id
      p.path = `${rootDir}\\${newDir}`
      decorate(p)
      return { newDirName: newDir, renamedFiles: p.certs.length, failed: [] }
    }

    case 'delete_person': {
      const p = find(String(a.dirName))
      persons = persons.filter((x) => x !== p)
      return null
    }

    case 'add_cert': {
      const p = find(String(a.dirName))
      const type = String(a.certType).trim()
      if (p.certs.some((c) => c.certType === type)) fail(`「${type}」这个类型已经有了，请先删除或改名`)
      const ext = 'png'
      const fileName = `${p.dirName}-${type}.${ext}`
      p.certs.push({
        fileName,
        certType: type,
        ext,
        size: 180000,
        modified: Date.now(),
        path: `${rootDir}\\${p.dirName}\\${fileName}`,
        previewable: true,
      })
      p.updated = Date.now()
      decorate(p)
      return fileName
    }

    case 'rename_cert': {
      const p = find(String(a.dirName))
      const type = String(a.certType).trim()
      const old = p.certs.find((c) => c.fileName === String(a.fileName))
      if (!old) fail('证件不存在', 'NOT_FOUND')
      if (p.certs.some((c) => c !== old && c.certType === type)) fail(`「${p.dirName}-${type}」已经存在了`)
      old.certType = type
      old.fileName = `${p.dirName}-${type}.${old.ext}`
      old.path = `${rootDir}\\${p.dirName}\\${old.fileName}`
      decorate(p)
      return old.fileName
    }

    case 'replace_cert': {
      const p = find(String(a.dirName))
      const old = p.certs.find((c) => c.fileName === String(a.fileName))
      if (!old) fail('证件不存在', 'NOT_FOUND')
      old.modified = Date.now()
      old.size = 260000
      p.updated = Date.now()
      return old.fileName
    }

    case 'delete_cert': {
      const p = find(String(a.dirName))
      p.certs = p.certs.filter((c) => c.fileName !== String(a.fileName))
      decorate(p)
      return null
    }

    case 'plan_normalize': {
      const items: RenamePlanItem[] = []
      for (const p of persons) {
        const expect = `${p.name}+${p.idCard}`
        if (expect !== p.dirName) {
          items.push({
            id: `dir:${p.dirName}`,
            kind: 'dir',
            dirRel: p.dirName,
            fromRel: p.dirName,
            toRel: expect,
            reason: '文件夹名含全角符号或空格',
          })
        }
      }
      return items
    }

    case 'apply_normalize': {
      const items = (a.items ?? []) as RenamePlanItem[]
      let done = 0
      for (const it of items) {
        const p = find(it.dirRel)
        if (it.kind === 'dir') {
          const oldDir = p.dirName
          p.dirName = it.toRel
          p.certs = p.certs.map((c) => {
            const rest = c.fileName.startsWith(`${oldDir}-`) ? c.fileName.slice(oldDir.length + 1) : c.fileName
            return { ...c, fileName: `${it.toRel}-${rest}`, path: `${rootDir}\\${it.toRel}\\${it.toRel}-${rest}` }
          })
          p.path = `${rootDir}\\${it.toRel}`
          decorate(p)
        }
        done++
      }
      const rep: RenameReport = { done, failed: [] }
      return rep
    }

    case 'parse_excel': {
      const rows: ExcelRow[] = [
        { row: 2, name: '何伟', idCard: mkId('11010119920812000'), error: '' },
        { row: 3, name: '许晴', idCard: mkId('32010219950326000'), error: '' },
        { row: 4, name: '邓超', idCard: mkId('44030419890417000'), error: '' },
        { row: 5, name: '测试2', idCard: mkId('31010419880715000'), error: '' },
        { row: 6, name: '测试错误', idCard: '12345', error: '身份证号应为 15 位或 18 位' },
      ]
      return rows
    }

    case 'batch_create': {
      const rows = (a.rows ?? []) as ExcelRow[]
      const dryRun = Boolean(a.dryRun)
      const out: ImportReport = { created: [], skipped: [], failed: [] }
      for (const r of rows) {
        if (r.error) {
          out.failed.push(`第 ${r.row} 行 ${r.name}：${r.error}`)
          continue
        }
        const dir = `${r.name}+${r.idCard}`
        if (persons.some((p) => p.dirName === dir)) {
          out.skipped.push(dir)
          continue
        }
        out.created.push(dir)
        if (!dryRun) persons.push(buildPerson(dir, r.name, r.idCard, [], ++seq))
      }
      return out
    }

    case 'read_image': {
      const path = String(a.path)
      const name = path.split('\\').pop() || '证件'
      const label = name.replace(/\.[a-z]+$/i, '').split('-').pop() || name
      const i = path.length % 5
      return { dataUrl: placeholder(label, name, tone(i)), width: 720, height: 450 }
    }

    case 'open_path':
      return null

    case 'load_settings':
      return settings

    case 'save_settings':
      settings = a.settings as unknown as Settings
      return null

    case 'cardgen_bootstrap': {
      const types = ensureCardTypes()
      const known = new Set(types.map((t) => t.name))
      const discovered: string[] = []
      for (const p of persons) for (const t of p.types) if (!known.has(t)) discovered.push(t)
      return {
        types,
        mapping: cardMapping,
        discovered: discovered.map((n) => ({ name: n })),
        exportDir: 'D:////示例数据////data////export',
      }
    }

    case 'cardgen_reset_types': {
      cardTypes = []
      return ensureCardTypes()
    }

    case 'cardgen_save_types':
      cardTypes = (a.types ?? []) as unknown as CertType[]
      return null

    case 'cardgen_save_mapping':
      cardMapping = (a.rules ?? []) as unknown as MappingRule[]
      return null

    case 'cardgen_missing': {
      const dirs = (a.dirs ?? []) as unknown as string[]
      const types = (a.types ?? []) as unknown as string[]
      return persons
        .filter((p) => !dirs.length || dirs.includes(p.dirName))
        .map((p) => ({
          dirName: p.dirName,
          name: p.name,
          have: types.filter((t) => p.types.includes(t)).length,
          missing: types.filter((t) => !p.types.includes(t)),
        }))
    }

    case 'cardgen_generate': {
      const dirs = (a.dirs ?? []) as unknown as string[]
      const types = (a.types ?? []) as unknown as string[]
      const list = persons.filter((p) => !dirs.length || dirs.includes(p.dirName))
      let images = 0
      for (const p of list) images += p.certs.filter((c) => types.includes(c.certType)).length
      if (!images) fail('这些人一个证件都没匹配到，换个证件类型或检查名单目录')
      return {
        path: 'D:////示例数据////data////export////证件汇编_示例.docx',
        people: list.length,
        images,
        skipped: [],
      }
    }

    case 'cardgen_export_types':
    case 'cardgen_export_mapping':
    case 'cardgen_export_records':
      return 12

    case 'cardgen_import_types':
    case 'cardgen_parse_types':
    case 'cardgen_base_types':
      return ensureCardTypes()

    case 'cardgen_import_mapping':
      return cardMapping

    // 小窗 / 独立窗口在浏览器里没有，返回空让界面照常渲染
    case 'mini_state':
      return false

    case 'dlg_open':
    case 'dlg_done':
    case 'dlg_current':
    case 'settings_open':
    case 'settings_hide':
      return null

    case 'mini_set_person':
    case 'mini_open':
    case 'mini_hide':
    case 'press_combo':
      return null

    case 'type_person_name':
      return '张三'

    case 'intake_plan_reverse': {
      const list = persons.slice(0, 4)
      return [
        ...list.map((p, i) => ({
          src: `D:////示例数据////散图////${p.name}-身份证正面.png`,
          fileName: `${p.name}-身份证正面.png`,
          personDir: p.dirName,
          personName: p.name,
          certType: '身份证正面',
          targetName: `${p.dirName}-身份证正面.png`,
          conflict: i === 1,
          needsDir: i >= 2,
          newPerson: i === 2,
          note:
            i === 1
              ? '目标已有同名文件，执行时跳过'
              : i === 2
                ? '名单里没有这个人，确认后按文件名新建'
                : i === 3
                  ? '目标里没有这个人的文件夹'
                  : '',
        })),
        {
          src: 'D:////示例数据////散图////扫描0001.png',
          fileName: '扫描0001.png',
          personDir: '',
          personName: '',
          certType: '',
          targetName: '',
          conflict: false,
          needsDir: false,
          newPerson: false,
          note: '对不上人',
        },
      ]
    }

    case 'intake_plan_sequence':
      return persons.slice(0, 3).map((p) => ({
        src: `D:////示例数据////拍照////IMG_1.png`,
        fileName: 'IMG_1.png',
        personDir: p.dirName,
        personName: p.name,
        certType: '身份证正面',
        targetName: `${p.dirName}-身份证正面.png`,
        conflict: false,
        needsDir: false,
        newPerson: false,
        note: '',
      }))

    case 'intake_apply':
      return { done: 3, skipped: 1, failed: [] }

    case 'app_info':
      return { version: '0.1.0', dataRoot: 'D:\\示例数据\\data', portable: true }

    default:
      fail(`未实现的示例命令：${cmd}`, 'OTHER')
  }
}
