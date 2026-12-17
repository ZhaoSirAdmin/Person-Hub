import { call } from './client'
import type { IntakeItem, IntakeReport } from '../types'

// 目标目录不在请求里传：落到哪由后端按设置里的「材料归位目标目录」决定，空 = 名单目录。
// 界面上那块只读显示，改的地方只有设置。

export const planReverse = (
  root: string,
  srcDir: string,
  defaultType: string,
  format = '',
  files: string[] = []
) => call<IntakeItem[]>('intake_plan_reverse', { root, srcDir, defaultType, format, files })

/** people 非空 = 手输的「姓名+身份证号」清单，按这串顺序发；为空就用名单目录里的人 */
export const planSequence = (
  root: string,
  srcDir: string,
  dirs: string[],
  types: string[],
  people: string[] = [],
  format = '',
  files: string[] = []
) =>
  call<IntakeItem[]>('intake_plan_sequence', { root, srcDir, dirs, types, people, format, files })

export type ApplyOpts = {
  moveFile: boolean
  /** 目标已有同名文件时：skip（默认）/ overwrite / copy */
  onConflict?: 'skip' | 'overwrite' | 'copy'
  /** 人员文件夹不存在时要不要建（手输名单时会碰到名单里还没有的人） */
  createDirs?: boolean
}

export const applyIntake = (root: string, items: IntakeItem[], opts: ApplyOpts) =>
  call<IntakeReport>('intake_apply', { root, items, opts })
