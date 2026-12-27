import { get, post } from './client'
import type { Me } from '@/types/api'

export const login = (username: string, password: string) =>
  post<Me>('/auth/login', { username, password }, { quiet: true })
export const logout = () => post<{ ok: boolean }>('/auth/logout', {}, { quiet: true })
export const me = () => get<Me>('/auth/me', { quiet: true })
