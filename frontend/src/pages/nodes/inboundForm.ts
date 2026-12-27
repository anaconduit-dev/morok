// Form state <-> API payload for inbounds. Kept free of React so it can be unit-tested.

import { splitList } from '@/lib/format'
import {
  required, validateHost, validateIp, validatePort, validateShortId, validateTag,
} from '@/lib/validators'
import type { Inbound, InboundPatch, InboundSpec, Protocol, Security, SecurityKind, Transport, TransportKind } from '@/types/api'

export const KEEP_KEY = '***'

export interface InboundFormState {
  tag: string
  protocol: Protocol
  listenAddr: string
  listenPort: string
  transportKind: TransportKind
  path: string
  host: string
  serviceName: string
  multiMode: boolean
  xhttpMode: string
  securityKind: SecurityKind
  tlsServerName: string
  tlsCert: string
  tlsKey: string
  tlsAlpn: string
  fingerprint: string
  realityDest: string
  realityServerNames: string
  realityPrivateKey: string
  realityPublicKey: string
  realityShortIds: string
  spiderX: string
  ssMethod: string
  sniffing: boolean
  publicHost: string
  publicPort: string
  remark: string
  enabled: boolean
  regenerateKeys: boolean
}

export function emptyInboundForm(): InboundFormState {
  return {
    tag: '', protocol: 'vless', listenAddr: '0.0.0.0', listenPort: '443',
    transportKind: 'tcp', path: '/', host: '', serviceName: '', multiMode: false, xhttpMode: '',
    securityKind: 'reality',
    tlsServerName: '', tlsCert: '', tlsKey: '', tlsAlpn: '', fingerprint: 'chrome',
    realityDest: '', realityServerNames: '', realityPrivateKey: '', realityPublicKey: '', realityShortIds: '', spiderX: '',
    ssMethod: 'aes-256-gcm', sniffing: true, publicHost: '', publicPort: '', remark: '', enabled: true, regenerateKeys: false,
  }
}

export function formFromInbound(i: Inbound): InboundFormState {
  const f = emptyInboundForm()
  f.tag = i.tag
  f.protocol = i.protocol
  f.listenAddr = i.listen_addr
  f.listenPort = String(i.listen_port)
  f.sniffing = i.sniffing
  f.publicHost = i.public_host ?? ''
  f.publicPort = i.public_port === null ? '' : String(i.public_port)
  f.remark = i.remark ?? ''
  f.enabled = i.enabled
  const method = i.protocol_settings['method']
  if (typeof method === 'string') f.ssMethod = method

  const t = i.transport
  f.transportKind = t.kind
  if (t.kind === 'ws' || t.kind === 'httpupgrade' || t.kind === 'xhttp') {
    f.path = t.path
    f.host = t.host ?? ''
  }
  if (t.kind === 'xhttp') f.xhttpMode = t.mode ?? ''
  if (t.kind === 'grpc') {
    f.serviceName = t.service_name
    f.multiMode = Boolean(t.multi_mode)
  }

  const s = i.security
  f.securityKind = s.kind
  if (s.kind === 'tls') {
    f.tlsServerName = s.server_name
    f.tlsCert = s.certificate_file
    f.tlsKey = s.key_file
    f.tlsAlpn = (s.alpn ?? []).join(', ')
    f.fingerprint = s.fingerprint ?? 'chrome'
  }
  if (s.kind === 'reality') {
    f.realityDest = s.dest
    f.realityServerNames = s.server_names.join(', ')
    f.realityPrivateKey = s.private_key ?? KEEP_KEY
    f.realityPublicKey = s.public_key ?? ''
    f.realityShortIds = s.short_ids.join(', ')
    f.fingerprint = s.fingerprint ?? 'chrome'
    f.spiderX = s.spider_x ?? ''
  }
  return f
}

export function buildTransport(f: InboundFormState): Transport {
  const host = f.host.trim() || null
  switch (f.transportKind) {
    case 'tcp':
      return { kind: 'tcp' }
    case 'ws':
      return { kind: 'ws', path: f.path.trim() || '/', host }
    case 'httpupgrade':
      return { kind: 'httpupgrade', path: f.path.trim() || '/', host }
    case 'xhttp':
      return { kind: 'xhttp', path: f.path.trim() || '/', host, mode: f.xhttpMode.trim() || null }
    case 'grpc':
      return { kind: 'grpc', service_name: f.serviceName.trim(), multi_mode: f.multiMode }
  }
}

export function buildSecurity(f: InboundFormState): Security {
  switch (f.securityKind) {
    case 'none':
      return { kind: 'none' }
    case 'tls':
      return {
        kind: 'tls',
        server_name: f.tlsServerName.trim(),
        certificate_file: f.tlsCert.trim(),
        key_file: f.tlsKey.trim(),
        alpn: splitList(f.tlsAlpn),
        fingerprint: f.fingerprint,
      }
    case 'reality':
      return {
        kind: 'reality',
        dest: f.realityDest.trim(),
        server_names: splitList(f.realityServerNames),
        // empty = the panel generates a key pair; "***" = keep the stored key
        private_key: f.realityPrivateKey.trim(),
        short_ids: splitList(f.realityShortIds),
        fingerprint: f.fingerprint,
        spider_x: f.spiderX.trim() || null,
      }
  }
}

function protocolSettings(f: InboundFormState): Record<string, unknown> {
  return f.protocol === 'shadowsocks' ? { method: f.ssMethod } : {}
}

const optionalPort = (v: string) => (v.trim() === '' ? null : Number(v))

export function toSpec(f: InboundFormState): InboundSpec {
  return {
    tag: f.tag.trim(),
    protocol: f.protocol,
    listen_addr: f.listenAddr.trim(),
    listen_port: Number(f.listenPort),
    transport: buildTransport(f),
    security: buildSecurity(f),
    protocol_settings: protocolSettings(f),
    sniffing: f.sniffing,
    public_host: f.publicHost.trim() || null,
    public_port: optionalPort(f.publicPort),
    remark: f.remark.trim() || null,
    enabled: f.enabled,
  }
}

export function toPatch(f: InboundFormState): InboundPatch {
  const { protocol: _protocol, ...rest } = toSpec(f)
  return { ...rest, regenerate_keys: f.regenerateKeys || undefined }
}

/** Field-name -> message. Empty object = valid. */
export function validateInboundForm(f: InboundFormState): Record<string, string> {
  const e: Record<string, string> = {}
  const add = (k: string, msg: string | null) => {
    if (msg) e[k] = msg
  }
  add('tag', validateTag(f.tag.trim()))
  add('listenAddr', validateIp(f.listenAddr.trim()))
  add('listenPort', validatePort(f.listenPort))
  if (f.publicHost.trim()) add('publicHost', validateHost(f.publicHost.trim(), 'Публичный хост'))
  if (f.publicPort.trim()) add('publicPort', validatePort(f.publicPort, 'Публичный порт'))

  if (f.transportKind === 'grpc') add('serviceName', required(f.serviceName, 'Имя сервиса'))

  if (f.securityKind === 'tls') {
    add('tlsServerName', required(f.tlsServerName, 'Server name'))
    add('tlsCert', required(f.tlsCert, 'Файл сертификата'))
    add('tlsKey', required(f.tlsKey, 'Файл ключа'))
  }
  if (f.securityKind === 'reality') {
    add('realityDest', required(f.realityDest, 'Dest'))
    if (splitList(f.realityServerNames).length === 0) e.realityServerNames = 'Укажите хотя бы один server name'
    for (const id of splitList(f.realityShortIds)) {
      const m = validateShortId(id)
      if (m) {
        e.realityShortIds = m
        break
      }
    }
    if (!['tcp', 'grpc', 'xhttp'].includes(f.transportKind)) {
      e.securityKind = 'Reality работает только с TCP, gRPC и XHTTP'
    }
  }
  if (f.protocol === 'vmess' && f.securityKind === 'reality') e.securityKind = 'VMess не поддерживает Reality'
  return e
}
