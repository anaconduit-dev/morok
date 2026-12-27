import { describe, expect, it } from 'vitest'
import { emptyUserForm, formFromUser, toPatch, toSpec, validateUserForm } from './userForm'
import type { PanelUser } from '@/types/api'

const user = (over: Partial<PanelUser> = {}): PanelUser => ({
  id: 'u', username: 'alice', xray_email: 'u-1', vless_uuid: '11111111-1111-1111-1111-111111111111', flow: 'xtls-rprx-vision',
  sub_token: 't'.repeat(32), telegram_id: null, traffic_limit_bytes: 0, used_bytes: 0, traffic_reset_at: null, max_devices: 0,
  expire_at: null, status: 'active', note: null, created_at: '', updated_at: '', group_ids: ['g1'], sub_url: 'https://s/s/x', ...over,
})

describe('user form', () => {
  it('validates a new user', () => {
    const f = emptyUserForm()
    expect(validateUserForm(f, false)).toEqual({ username: expect.any(String) })
    f.username = 'alice'
    expect(validateUserForm(f, false)).toEqual({})
    f.limitGb = '-1'
    f.maxDevices = '1.5'
    f.telegramId = 'abc'
    f.expiryDays = '0'
    expect(Object.keys(validateUserForm(f, false)).sort()).toEqual(['expiryDays', 'limitGb', 'maxDevices', 'telegramId'])
    f.expiryMode = 'date'
    f.expiryDate = ''
    expect(validateUserForm(f, false).expiryDate).toBeTruthy()
  })

  it('builds a create payload', () => {
    const f = emptyUserForm()
    f.username = 'alice'
    f.groupIds = ['g1']
    f.limitGb = '100'
    f.maxDevices = '3'
    f.telegramId = '123456'
    const spec = toSpec(f)
    expect(spec).toMatchObject({
      username: 'alice', traffic_limit_bytes: 100 * 1024 ** 3, max_devices: 3, telegram_id: 123456, group_ids: ['g1'], expire_in_days: 30,
    })
    expect('vless_uuid' in spec).toBe(false)
    f.expiryMode = 'never'
    expect('expire_in_days' in toSpec(f)).toBe(false)
    f.vlessUuid = ' 11111111-1111-1111-1111-111111111111 '
    expect(toSpec(f).vless_uuid).toBe('11111111-1111-1111-1111-111111111111')
  })

  it('edit round-trip and patch semantics', () => {
    const u = user({ traffic_limit_bytes: 5 * 1024 ** 3, expire_at: '2030-01-01T00:00:00.000Z', max_devices: 2, telegram_id: 42 })
    const f = formFromUser(u)
    expect(f.limitGb).toBe('5')
    expect(f.expiryMode).toBe('date')
    expect(f.telegramId).toBe('42')
    expect(validateUserForm(f, true)).toEqual({})
    const patch = toPatch(f, u)
    expect(patch).toMatchObject({ traffic_limit_bytes: 5 * 1024 ** 3, max_devices: 2, telegram_id: 42, expire_at: '2030-01-01T00:00:00.000Z', status: 'active' })

    f.expiryMode = 'never'
    f.limitGb = ''
    f.enabled = false
    expect(toPatch(f, u)).toMatchObject({ expire_at: null, traffic_limit_bytes: 0, status: 'disabled' })
  })

  it('does not touch system-managed statuses', () => {
    const u = user({ status: 'expired' })
    expect('status' in toPatch(formFromUser(u), u)).toBe(false)
    const t = user({ status: 'traffic_exceeded' })
    expect('status' in toPatch(formFromUser(t), t)).toBe(false)
  })
})
