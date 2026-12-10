import { call } from './client'
import type { PersonChange } from '../types'

export const createPerson = (root: string, name: string, idCard: string) =>
  call<string>('create_person', { root, name, idCard })

export const updatePerson = (root: string, dirName: string, name: string, idCard: string) =>
  call<PersonChange>('update_person', { root, dirName, name, idCard })

export const deletePerson = (root: string, dirName: string) =>
  call<void>('delete_person', { root, dirName })
