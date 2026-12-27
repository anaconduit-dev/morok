import { required, validateTag, validateUuid } from '@/lib/validators'
import type { Outbound, OutboundKind, OutboundPatch, OutboundSpec, Protocol } from '@/types/api'

export const KEEP = '***'

export interface OutboundFormState {
  tag: string
  kind: OutboundKind
  targetInboundId: string
  credId: string
  credPassword: string
  credFlow: string
  credMethod: string
  proxyJson: string
  enabled: boolean
}

export function emptyOutboundForm(): OutboundFormState {
  return {
    tag: '', kind: 'cascade', targetInboundId: '', credId: '', credPassword: '', credFlow: 'xtls-rprx-vision',
    credMethod: 'aes-256-gcm', proxyJson: '{\n  "protocol": "socks",\n  "settings": { "servers": [] }\n}', enabled: true,
  }
}

export function formFromOutbound(o: Outbound): OutboundFormState {
  const f = emptyOutboundForm()
  f.tag = o.tag
  f.kind = o.kind
  f.enabled = o.enabled
  f.targetInboundId = o.target_inbound_id ?? ''
  const s = o.settings
  if (o.kind === 'cascade') {
    f.credId = typeof s.id === 'string' ? s.id : ''
    f.credPassword = typeof s.password === 'string' ? s.password : ''
    f.credFlow = typeof s.flow === 'string' ? s.flow : ''
    f.credMethod = typeof s.method === 'string' ? s.method : 'aes-256-gcm'
  }
  if (o.kind === 'proxy') f.proxyJson = JSON.stringify(s, null, 2)
  return f
}

/** What the credential fields mean depends on the protocol of the target inbound. */
export function buildSettings(f: OutboundFormState, targetProtocol: Protocol | null): Record<string, unknown> {
  if (f.kind === 'proxy') {
    try {
      const v: unknown = JSON.parse(f.proxyJson)
      return v !== null && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {}
    } catch {
      return {}
    }
  }
  if (f.kind !== 'cascade') return {}
  switch (targetProtocol) {
    case 'vless': {
      const s: Record<string, unknown> = { id: f.credId.trim() }
      if (f.credFlow) s.flow = f.credFlow
      return s
    }
    case 'vmess':
      return { id: f.credId.trim() }
    case 'trojan':
      return { password: f.credPassword.trim() }
    case 'shadowsocks':
      return { password: f.credPassword.trim(), method: f.credMethod }
    default:
      return {}
  }
}

export function validateOutboundForm(f: OutboundFormState, targetProtocol: Protocol | null): Record<string, string> {
  const e: Record<string, string> = {}
  const add = (k: string, m: string | null) => {
    if (m) e[k] = m
  }
  add('tag', validateTag(f.tag.trim()))
  if (f.kind === 'cascade') {
    if (!f.targetInboundId) e.targetInboundId = 'Выберите целевой инбаунд'
    if (targetProtocol === 'vless' || targetProtocol === 'vmess') {
      add('credId', f.credId === KEEP ? null : validateUuid(f.credId.trim()))
    }
    if (targetProtocol === 'trojan' || targetProtocol === 'shadowsocks') {
      add('credPassword', f.credPassword === KEEP ? null : required(f.credPassword, 'Пароль'))
    }
  }
  if (f.kind === 'proxy') {
    try {
      const v: unknown = JSON.parse(f.proxyJson)
      if (v === null || typeof v !== 'object' || Array.isArray(v)) e.proxyJson = 'Ожидается JSON-объект'
      else if (typeof (v as Record<string, unknown>).protocol !== 'string') e.proxyJson = 'Нужно поле "protocol"'
    } catch (err) {
      e.proxyJson = `Некорректный JSON: ${err instanceof Error ? err.message : String(err)}`
    }
  }
  return e
}

export function toSpec(f: OutboundFormState, targetProtocol: Protocol | null): OutboundSpec {
  return {
    tag: f.tag.trim(),
    kind: f.kind,
    settings: buildSettings(f, targetProtocol),
    target_inbound_id: f.kind === 'cascade' ? f.targetInboundId : null,
    enabled: f.enabled,
  }
}

export function toPatch(f: OutboundFormState, targetProtocol: Protocol | null): OutboundPatch {
  const { kind: _kind, ...rest } = toSpec(f, targetProtocol)
  return rest
}
