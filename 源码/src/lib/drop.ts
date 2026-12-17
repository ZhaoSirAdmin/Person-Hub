import { checkPath } from '../api/sys'

/** 路径所在文件夹（去掉最后一段） */
export function dirOf(p: string) {
  const i = Math.max(p.lastIndexOf('\\'), p.lastIndexOf('/'))
  return i > 0 ? p.slice(0, i) : p
}

/**
 * 把一次拖放里的路径分成「文件夹」和「文件」。
 *
 * 别靠路径末尾有没有 `/` 或 `\` 判断：Tauri 拖放给的目录路径**不带**尾斜杠，
 * 那样会把文件夹当文件、路径取成它的上一级。挨个问后端 checkPath 才准。
 */
export async function classifyDrop(paths: string[]): Promise<{ dirs: string[]; files: string[] }> {
  const infos = await Promise.all(paths.map((x) => checkPath(x).catch(() => null)))
  return {
    dirs: paths.filter((_, i) => infos[i]?.isDir),
    files: paths.filter((_, i) => !!infos[i] && !infos[i]!.isDir),
  }
}
