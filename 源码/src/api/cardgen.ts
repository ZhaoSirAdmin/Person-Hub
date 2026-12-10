import { call } from './client'
import type {
  CardgenBootstrap,
  CertType,
  GenOpts,
  GenResult,
  MappingRule,
  MissingRow,
} from '../types'

export const cardgenBootstrap = (root: string) =>
  call<CardgenBootstrap>('cardgen_bootstrap', { root })

export const saveTypes = (types: CertType[]) => call<void>('cardgen_save_types', { types })

export const resetTypes = () => call<CertType[]>('cardgen_reset_types')

export const saveMapping = (rules: MappingRule[]) =>
  call<void>('cardgen_save_mapping', { rules })

export const checkMissing = (root: string, dirs: string[], types: string[]) =>
  call<MissingRow[]>('cardgen_missing', { root, dirs, types })

export const generateDoc = (
  root: string,
  dirs: string[],
  types: string[],
  rules: MappingRule[],
  opts: GenOpts,
  outDir?: string
) => call<GenResult>('cardgen_generate', { root, dirs, types, rules, opts, outDir: outDir || null })

export const exportTypes = (path: string, types?: CertType[]) =>
  call<number>('cardgen_export_types', { path, types: types ?? null })
export const importTypes = (path: string) => call<CertType[]>('cardgen_import_types', { path })
/** 只读一份 Excel 里的类型，不落盘 */
export const parseTypes = (path: string) => call<CertType[]>('cardgen_parse_types', { path })
/** card.txt 基准清单，不落盘 */
export const baseTypes = () => call<CertType[]>('cardgen_base_types')
export const exportMapping = (path: string) => call<number>('cardgen_export_mapping', { path })
export const importMapping = (path: string) => call<MappingRule[]>('cardgen_import_mapping', { path })
export const exportRecords = (path: string) => call<number>('cardgen_export_records', { path })
