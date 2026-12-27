import { describe, expect, it } from 'vitest'
import { buildSettings, emptyOutboundForm, formFromOutbound, toPatch, toSpec, validateOutboundForm } from './outboundForm'
import type { Outbound } from '@/types/api'

const UUID = '11111111-1111-1111-1111-111111111111'

describe('outbound form', () => {
  it('cascade credentials follow the target protocol', () => {
    const f = emptyOutboundForm()
    f.credId = UUID
    f.credPassword = 'pw'
    expect(buildSettings(f, 'vless')).toEqual({ id: UUID, flow: 'xtls-rprx-vision' })
    expect(buildSettings(f, 'vmess')).toEqual({ id: UUID })
    expect(buildSettings(f, 'trojan')).toEqual({ password: 'pw' })
    expect(buildSettings(f, 'shadowsocks')).toEqual({ password: 'pw', method: 'aes-256-gcm' })
    f.credFlow = ''
    expect(buildSettings(f, 'vless')).toEqual({ id: UUID })
  })

  it('validates per kind', () => {
    const f = emptyOutboundForm()
    expect(Object.keys(validateOutboundForm(f, 'vless')).sort()).toEqual(['credId', 'tag', 'targetInboundId'])
    f.tag = 'to-nl'
    f.targetInboundId = 'inb'
    f.credId = UUID
    expect(validateOutboundForm(f, 'vless')).toEqual({})
    f.credId = '***'
    expect(validateOutboundForm(f, 'vless')).toEqual({}) // keep stored credential
    f.kind = 'proxy'
    f.proxyJson = '{ nope'
    expect(validateOutboundForm(f, null).proxyJson).toBeTruthy()
    f.proxyJson = '{"a":1}'
    expect(validateOutboundForm(f, null).proxyJson).toMatch(/protocol/)
    f.proxyJson = '{"protocol":"socks"}'
    expect(validateOutboundForm(f, null)).toEqual({})
  })

  it('builds specs and patches', () => {
    const f = emptyOutboundForm()
    f.tag = ' to-nl '
    f.targetInboundId = 'inb-1'
    f.credId = UUID
    const spec = toSpec(f, 'vless')
    expect(spec).toMatchObject({ tag: 'to-nl', kind: 'cascade', target_inbound_id: 'inb-1' })
    expect('kind' in toPatch(f, 'vless')).toBe(false)

    f.kind = 'freedom'
    expect(toSpec(f, null)).toMatchObject({ settings: {}, target_inbound_id: null })
  })

  it('loads an existing cascade with redacted credentials', () => {
    const o: Outbound = {
      id: 'o', node_id: 'n', tag: 'to-nl', kind: 'cascade', settings: { id: '***', flow: 'xtls-rprx-vision' },
      target_inbound_id: 'inb', enabled: true, created_at: '', updated_at: '',
    }
    const f = formFromOutbound(o)
    expect(f.credId).toBe('***')
    expect(f.targetInboundId).toBe('inb')
    expect(toSpec(f, 'vless').settings).toEqual({ id: '***', flow: 'xtls-rprx-vision' })
  })
})
