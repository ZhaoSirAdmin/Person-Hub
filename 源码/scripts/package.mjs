// scripts/package.mjs —— 一次构建，成品全落 <项目根>/输出/
// 用法：node scripts/package.mjs              默认：只出便携版（文件夹版），构建后清场
//       node scripts/package.mjs --keep-deps  只清垃圾，留住 target 和 node_modules（平时迭代用）
//       node scripts/package.mjs --setup      额外产 NSIS 安装版（用户明确要才加）
import { execSync } from 'node:child_process'
import {
  mkdirSync,
  readFileSync,
  readdirSync,
  cpSync,
  writeFileSync,
  rmSync,
  existsSync,
  unlinkSync,
  rmdirSync,
  renameSync,
  chmodSync,
} from 'node:fs'
import { join, dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..') // = 源码/
const out = resolve(root, '..', '输出') // = 项目根/输出
const conf = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8'))
const { productName: name, version } = conf
const withSetup = process.argv.includes('--setup')
const keepDeps = process.argv.includes('--keep-deps')
/** --no-build：跳过编译，只把现有 target/release 的产物重新组装（程序开着时用这个最省事） */
const noBuild = process.argv.includes('--no-build')
/** --fresh：连 data/ 一起清掉（只有第一次交付或要重置用户配置时才用） */
const fresh = process.argv.includes('--fresh')

// 版本号只认 tauri.conf.json，另两处必须同步（10.6）
const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
if (pkg.version !== version) {
  console.error(`版本不一致：package.json ${pkg.version} / tauri.conf.json ${version}`)
  process.exit(1)
}

const toml = readFileSync(join(root, 'src-tauri/Cargo.toml'), 'utf8')
const pkgBlock = toml.split(/^\[/m).find((s) => s.startsWith('package]')) ?? ''
const crate = /name\s*=\s*"([^"]+)"/.exec(pkgBlock)?.[1]

const SUBS = ['settings', 'db', 'backup', 'export', 'asset', 'log', 'resource', 'bin']

// ① 构建（在 源码/ 里跑）
if (noBuild) {
  console.log('> 跳过编译，直接用 src-tauri/target/release 里的产物')
} else {
  console.log('> 构建前端与 Rust …')
  execSync(withSetup ? 'pnpm tauri build' : 'pnpm tauri build --no-bundle', {
    cwd: root,
    stdio: 'inherit',
  })
}

// 编译产物路径：改过 CARGO_TARGET_DIR 的项目自动跟随，没改的回落默认（3.5）
const targetDir = process.env.CARGO_TARGET_DIR
  ? resolve(process.env.CARGO_TARGET_DIR)
  : join(root, 'src-tauri/target')
const binDir = join(targetDir, 'release')
const exe = [conf.mainBinaryName, name, crate]
  .filter(Boolean)
  .map((n) => join(binDir, `${n}.exe`))
  .find(existsSync)
if (!exe) throw new Error(`没找到裸 exe，检查 ${binDir}`)

// ② 清空 输出/（只放成品，不留上一版）
// 有些环境（沙箱/安全软件）会拦整树删除，那就退化成逐层删，别让清场把打包带崩
function removeDir(dir) {
  if (!existsSync(dir)) return
  try {
    rmSync(dir, { recursive: true, force: true })
    return
  } catch {
    /* 落到下面逐层删 */
  }
  let entries = []
  try {
    entries = readdirSync(dir, { withFileTypes: true })
  } catch {
    return
  }
  for (const e of entries) {
    const p = join(dir, e.name)
    if (e.isDirectory()) removeDir(p)
    else {
      try {
        unlinkSync(p)
      } catch {
        /* 删不掉就留着，后面 cpSync 会覆盖 */
      }
    }
  }
  try {
    rmdirSync(dir)
  } catch {
    /* 目录被占用就留着 */
  }
}

// 默认保留已有 data/：用户在里面存的名单路径、模板、类型清单不能因为换个 exe 就没了
if (fresh) {
  removeDir(out)
} else {
  mkdirSync(out, { recursive: true })
}

// ③ 安装版按需
let setupFile = null
if (withSetup) {
  const nsisDir = join(binDir, 'bundle/nsis')
  const setup = readdirSync(nsisDir).find((f) => f.endsWith('-setup.exe'))
  if (!setup) throw new Error('没找到 NSIS 安装包')
  mkdirSync(out, { recursive: true })
  setupFile = join(out, setup)
  cpSync(join(nsisDir, setup), setupFile)
}

// 覆盖写：有些环境会拦「删除后再写入」，那就先写临时名，再换名顶上
function replaceFile(src, dest) {
  if (existsSync(dest)) {
    try {
      chmodSync(dest, 0o666)
    } catch {
      /* 只读属性改不动就继续试 */
    }
  }
  try {
    cpSync(src, dest)
    return
  } catch {
    /* 落到下面换名 */
  }
  const tmp = `${dest}.new`
  cpSync(src, tmp)
  const bak = `${dest}.old`
  if (existsSync(dest)) {
    try {
      renameSync(dest, bak)
    } catch {
      /* 换不动就直接覆盖试一次 */
    }
  }
  renameSync(tmp, dest)
  if (existsSync(bak)) {
    try {
      unlinkSync(bak)
    } catch {
      /* 留个 .old 不影响使用 */
    }
  }
}

// ④ 便携文件夹版：exe 与 data 同级
const appDir = join(out, name)
mkdirSync(appDir, { recursive: true })
replaceFile(exe, join(appDir, `${name}.exe`))

const data = join(appDir, 'data')
for (const s of SUBS) mkdirSync(join(data, s), { recursive: true })  // 已存在就保留里面的文件
writeFileSync(join(data, '.portable'), `portable ${version}\n`, 'utf8')

if (existsSync(join(root, 'resources'))) {
  cpSync(join(root, 'resources'), join(data, 'resource'), { recursive: true })
}

writeFileSync(
  join(data, '使用说明.txt'),
  [
    '证件管家 —— 使用说明',
    '',
    '1. 双击「证件管家.exe」启动。程序自己的配置和日志都在本文件夹的 data 目录里，',
    '   名单和证件仍在你自己选的那个目录，程序只做读写，不会搬走它们。',
    '2. 换电脑：把整个「证件管家」文件夹一起拷走，别只拷 exe；升级时只替换 exe，',
    '   data 目录原样保留。不要放在 C:\\Program Files 或网络盘、U 盘里直接运行。',
    '3. 首次运行若提示「Windows 已保护你的电脑」：点「更多信息」→「仍要运行」；',
    '   被 360 / 火绒拦截就选「允许程序运行」并把所在目录加进信任区。本程序不联网。',
    '',
  ].join('\r\n'),
  'utf8'
)

// ⑤ 组装自检（脚本里查，别靠肉眼）
const assert = (ok, msg) => {
  if (!ok) {
    console.error('自检失败：' + msg)
    process.exit(1)
  }
}
const outEntries = readdirSync(out)
assert(
  withSetup ? outEntries.length === 2 : outEntries.length === 1,
  `输出/ 下应只有程序名文件夹${withSetup ? '和 setup.exe' : ''}，实际：${outEntries.join(', ')}`
)
const appEntries = readdirSync(appDir)
assert(
  appEntries.length === 2 && appEntries.includes('data') && appEntries.includes(`${name}.exe`),
  `输出/${name}/ 下应只有 exe 和 data，实际：${appEntries.join(', ')}`
)
const dataEntries = readdirSync(data).sort()
assert(
  dataEntries.includes('.portable') && SUBS.every((s) => dataEntries.includes(s)),
  `data/ 下缺 .portable 或某个标准子目录：${dataEntries.join(', ')}`
)

// ⑥ 清场（10.11）：只删白名单，.git / 示例图 / 源码一律不碰
// --keep-deps 时保留 _dev（示例数据留着方便试功能），全量清场才删
const CLEAN = ['dist']
if (!keepDeps) {
  CLEAN.push('_dev', 'node_modules')
  if (existsSync(targetDir)) {
    console.log('要删的构建缓存：', targetDir)
    rmSync(targetDir, { recursive: true, force: true })
  }
}
for (const rel of CLEAN) {
  const p = join(root, rel)
  if (!existsSync(p)) continue
  try {
    rmSync(p, { recursive: true, force: true })
    console.log('已清理', rel)
  } catch (e) {
    console.warn(`清场跳过 ${rel}（可能被占用或受系统保护）：${e.message}`)
  }
}

console.log('')
console.log('成品已生成：', out)
if (setupFile) console.log('  安装包  ', setupFile)
console.log('  便携版  ', appDir)
