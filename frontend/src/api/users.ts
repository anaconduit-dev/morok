import { del, get, patch, post, qs } from './client'
import type { BulkRequest, BulkResult, PanelUser, UserList, UserPatch, UserQuery, UserSpec } from '@/types/api'

export const listUsers = (q: UserQuery) =>
  get<UserList>(`/users${qs({ search: q.search, status: q.status, group_id: q.group_id, limit: q.limit, offset: q.offset })}`)
export const getUser = (id: string) => get<PanelUser>(`/users/${id}`)
export const createUser = (spec: UserSpec) => post<PanelUser>('/users', spec)
export const updateUser = (id: string, body: UserPatch) => patch<PanelUser>(`/users/${id}`, body)
export const deleteUser = (id: string) => del(`/users/${id}`)
export const resetTraffic = (id: string) => post<PanelUser>(`/users/${id}/reset-traffic`)
export const extendUser = (id: string, days: number) => post<PanelUser>(`/users/${id}/extend`, { days })
export const enableUser = (id: string) => post<PanelUser>(`/users/${id}/enable`)
export const disableUser = (id: string) => post<PanelUser>(`/users/${id}/disable`)
export const rotateCredentials = (id: string) => post<PanelUser>(`/users/${id}/rotate-credentials`)
export const rotateSubToken = (id: string) => post<PanelUser>(`/users/${id}/rotate-sub-token`)
export const bulkUsers = (req: BulkRequest) => post<BulkResult>('/users/bulk', req)
