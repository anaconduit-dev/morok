import { describe, expect, it } from 'vitest'
import { buildSecurity, buildTransport, emptyInboundForm, formFromInbound, toPatch, toSpec, validateInboundForm } from './inboundForm'
import type { Inbound } from '@/types/api'

describe('inbound form', () => {
  it('builds a Reality spec', () => {
    const f = emptyInboundForm()
    f.tag = ' vless-reality '
    f.realityDest = 'www.example.com:443'
    f.realityServerNames = 'www.example.com, example.com'
    f.publicHost = 'de1.example.com'
    const spec = toSpec(f)
    expect(spec.tag).toBe('vless-reality')
    expect(spec.listen_port).toBe(443)
    expect(spec.transport).toEqual({ kind: 'tcp' })
    expect(spec.security).toMatchObject({ kind: 'reality', server_names: ['www.example.com', 'example.com'], private_key: '', short_ids: [] })
    expect(spec.public_host).toBe('de1.example.com')
    expect(spec.public_port).toBeNull()
    expect(validateInboundForm(f)).toEqual({})
  })

  it('transports and security variants', () => {
    const f = emptyInboundForm()
    f.transportKind = 'ws'
    f.path = ''
    f.host = 'cdn.example.com'
    expect(buildTransport(f)).toEqual({ kind: 'ws', path: '/', host: 'cdn.example.com' })
    f.transportKind = 'grpc'
    f.serviceName = 'svc'
    f.multiMode = true
    expect(buildTransport(f)).toEqual({ kind: 'grpc', service_name: 'svc', multi_mode: true })
    f.securityKind = 'tls'
    f.tlsServerName = 'cdn.example.com'
    f.tlsCert = '/c.pem'
    f.tlsKey = '/k.pem'
    f.tlsAlpn = 'h2, http/1.1'
    expect(buildSecurity(f)).toMatchObject({ kind: 'tls', alpn: ['h2', 'http/1.1'] })
  })

  it('validates', () => {
    const f = emptyInboundForm()
    expect(Object.keys(validateInboundForm(f)).sort()).toEqual(['realityDest', 'realityServerNames', 'tag'])
    f.tag = 'ok'
    f.realityDest = 'd:443'
    f.realityServerNames = 'd'
    f.transportKind = 'ws'
    expect(validateInboundForm(f).securityKind).toMatch(/Reality/)
    f.transportKind = 'tcp'
    f.realityShortIds = 'xyz'
    expect(validateInboundForm(f).realityShortIds).toBeTruthy()
    f.realityShortIds = 'ab12'
    f.protocol = 'vmess'
    expect(validateInboundForm(f).securityKind).toMatch(/VMess/)
    f.protocol = 'vless'
    f.listenPort = '70000'
    expect(validateInboundForm(f).listenPort).toBeTruthy()
  })

  it('round-trips an existing inbound and keeps the stored key on edit', () => {
    const inbound: Inbound = {
      id: 'i', node_id: 'n', tag: 'vless-reality', protocol: 'vless', listen_addr: '0.0.0.0', listen_port: 443,
      transport: { kind: 'tcp' },
      security: { kind: 'reality', dest: 'd:443', server_names: ['d'], private_key: '***', public_key: 'PUB', short_ids: ['ab12'], fingerprint: 'chrome', spider_x: null },
      protocol_settings: {}, sniffing: true, public_host: 'h.example.com', public_port: 443, remark: null, enabled: true,
      created_at: '', updated_at: '',
    }
    const f = formFromInbound(inbound)
    expect(f.realityPrivateKey).toBe('***')
    expect(f.realityPublicKey).toBe('PUB')
    const patch = toPatch(f)
    expect('protocol' in patch).toBe(false)
    expect(patch.security).toMatchObject({ kind: 'reality', private_key: '***', short_ids: ['ab12'] })
    expect(patch.regenerate_keys).toBeUndefined()
    f.regenerateKeys = true
    expect(toPatch(f).regenerate_keys).toBe(true)
  })

  it('shadowsocks carries the cipher', () => {
    const f = emptyInboundForm()
    f.protocol = 'shadowsocks'
    f.securityKind = 'none'
    f.ssMethod = 'chacha20-poly1305'
    expect(toSpec(f).protocol_settings).toEqual({ method: 'chacha20-poly1305' })
  })
})
