// User form state <-> API payloads (React-free, unit-tested).

import { bytesToGb, fromLocalInput, gbToBytes, toLocalInput } from '@/lib/format'
import { validateNonNegativeNumber, validateSubToken, validateUsername, validateUuid } from '@/lib/validators'
import type { PanelUser, UserPatch, UserSpec } from '@/types/api'

export type ExpiryMode = 'never' | 'days' | 'date'

export interface UserFormState {
  username: string
  groupIds: string[]
  limitGb: string
  expiryMode: ExpiryMode
  expiryDays: string
  expiryDate: string
  maxDevices: string
  flow: string
  telegramId: string
  note: string
  enabled: boolean
  vlessUuid: string
  subToken: string
  password: string
}

export function emptyUserForm(): UserFormState {
  return {
    username: '', groupIds: [], limitGb: '', expiryMode: 'days', expiryDays: '30', expiryDate: '', maxDevices: '0',
    flow: 'xtls-rprx-vision', telegramId: '', note: '', enabled: true, vlessUuid: '', subToken: '', password: '',
  }
}

export function formFromUser(u: PanelUser): UserFormState {
  return {
    username: u.username,
    groupIds: u.group_ids,
    limitGb: u.traffic_limit_bytes > 0 ? String(bytesToGb(u.traffic_limit_bytes)) : '',
    expiryMode: u.expire_at ? 'date' : 'never',
    expiryDays: '30',
    expiryDate: toLocalInput(u.expire_at),
    maxDevices: String(u.max_devices),
    flow: u.flow,
    telegramId: u.telegram_id === null ? '' : String(u.telegram_id),
    note: u.note ?? '',
    enabled: u.status !== 'disabled',
    vlessUuid: '',
    subToken: '',
    password: '',
  }
}

export function validateUserForm(f: UserFormState, editing: boolean): Record<string, string> {
  const e: Record<string, string> = {}
  const add = (k: string, m: string | null) => {
    if (m) e[k] = m
  }
  add('username', validateUsername(f.username))
  add('limitGb', validateNonNegativeNumber(f.limitGb, 'Лимит'))
  const devices = Number(f.maxDevices)
  if (!Number.isInteger(devices) || devices < 0 || devices > 1000) e.maxDevices = 'Устройства: целое число 0–1000'
  if (f.telegramId.trim() && !/^\d{1,18}$/.test(f.telegramId.trim())) e.telegramId = 'Telegram ID: только цифры'
  if (f.expiryMode === 'days') {
    const d = Number(f.expiryDays)
    if (!Number.isInteger(d) || d < 1 || d > 36500) e.expiryDays = 'Срок: 1–36500 дней'
  }
  if (f.expiryMode === 'date') {
    const iso = fromLocalInput(f.expiryDate)
    if (!iso) e.expiryDate = 'Укажите дату и время'
    else if (!editing && new Date(iso).getTime() <= Date.now()) e.expiryDate = 'Дата должна быть в будущем'
  }
  if (!editing) {
    if (f.vlessUuid.trim()) add('vlessUuid', validateUuid(f.vlessUuid.trim()))
    if (f.subToken.trim()) add('subToken', validateSubToken(f.subToken.trim()))
    if (f.password.trim() && f.password.trim().length < 8) e.password = 'Пароль: не короче 8 символов'
  }
  return e
}

const limitBytes = (f: UserFormState) => (f.limitGb.trim() === '' ? 0 : gbToBytes(Number(f.limitGb)))
const telegram = (f: UserFormState) => (f.telegramId.trim() === '' ? null : Number(f.telegramId))

export function toSpec(f: UserFormState): UserSpec {
  const spec: UserSpec = {
    username: f.username,
    traffic_limit_bytes: limitBytes(f),
    max_devices: Number(f.maxDevices),
    flow: f.flow,
    telegram_id: telegram(f),
    note: f.note.trim() || null,
    group_ids: f.groupIds,
  }
  if (f.expiryMode === 'days') spec.expire_in_days = Number(f.expiryDays)
  if (f.expiryMode === 'date') spec.expire_at = fromLocalInput(f.expiryDate)
  if (f.vlessUuid.trim()) spec.vless_uuid = f.vlessUuid.trim()
  if (f.subToken.trim()) spec.sub_token = f.subToken.trim()
  if (f.password.trim()) spec.password = f.password.trim()
  return spec
}

export function toPatch(f: UserFormState, original: PanelUser): UserPatch {
  const patch: UserPatch = {
    username: f.username,
    traffic_limit_bytes: limitBytes(f),
    max_devices: Number(f.maxDevices),
    flow: f.flow,
    telegram_id: telegram(f),
    note: f.note.trim() || null,
    group_ids: f.groupIds,
    expire_at: f.expiryMode === 'never' ? null : fromLocalInput(f.expiryDate),
  }
  // expired / traffic_exceeded are system states and recover on their own
  if (original.status === 'active' || original.status === 'disabled') {
    patch.status = f.enabled ? 'active' : 'disabled'
  }
  return patch
}
