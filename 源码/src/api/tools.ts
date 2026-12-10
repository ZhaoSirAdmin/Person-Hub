import { call } from './client'
import type { ExcelRow, ImportReport, RenamePlanItem, RenameReport } from '../types'

export const planNormalize = (root: string) =>
  call<RenamePlanItem[]>('plan_normalize', { root })

export const applyNormalize = (root: string, items: RenamePlanItem[]) =>
  call<RenameReport>('apply_normalize', { root, items })

export const parseExcel = (path: string) => call<ExcelRow[]>('parse_excel', { path })

export const batchCreate = (root: string, rows: ExcelRow[], dryRun: boolean) =>
  call<ImportReport>('batch_create', { root, rows, dryRun })

/** 导出一份导入用的 Excel 模板（表头 + 说明页） */
export const exportPersonTemplate = (path: string) =>
  call<void>('export_person_template', { path })
