import { call } from './client'

export const addCert = (root: string, dirName: string, certType: string, srcPath: string) =>
  call<string>('add_cert', { root, dirName, certType, srcPath })

export const renameCert = (root: string, dirName: string, fileName: string, newType: string) =>
  call<string>('rename_cert', { root, dirName, fileName, newType })

export const replaceCert = (root: string, dirName: string, fileName: string, srcPath: string) =>
  call<string>('replace_cert', { root, dirName, fileName, srcPath })

export const deleteCert = (root: string, dirName: string, fileName: string) =>
  call<void>('delete_cert', { root, dirName, fileName })
