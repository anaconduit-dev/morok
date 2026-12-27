import { del, get, patch, post } from './client'
import type { Group, GroupPatch, GroupSpec } from '@/types/api'

export const listGroups = () => get<Group[]>('/groups')
export const createGroup = (spec: GroupSpec) => post<Group>('/groups', spec)
export const updateGroup = (id: string, body: GroupPatch) => patch<Group>(`/groups/${id}`, body)
export const deleteGroup = (id: string) => del(`/groups/${id}`)
