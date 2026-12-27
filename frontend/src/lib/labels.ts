import type {
  ClientFormat, MatchKind, NodeStatus, OutboundKind, Protocol, SecurityKind, TransportKind, UserStatus,
} from '@/types/api'

export const NODE_STATUS_LABEL: Record<NodeStatus, string> = {
  pending: 'Ожидает',
  online: 'В сети',
  offline: 'Не в сети',
  degraded: 'Проблемы',
  revoked: 'Отозвана',
}

export const USER_STATUS_LABEL: Record<UserStatus, string> = {
  active: 'Активен',
  disabled: 'Отключён',
  expired: 'Истёк',
  traffic_exceeded: 'Трафик исчерпан',
}

export const PROTOCOL_LABEL: Record<Protocol, string> = {
  vless: 'VLESS',
  vmess: 'VMess',
  trojan: 'Trojan',
  shadowsocks: 'Shadowsocks',
}

export const TRANSPORT_LABEL: Record<TransportKind, string> = {
  tcp: 'TCP (RAW)',
  ws: 'WebSocket',
  grpc: 'gRPC',
  httpupgrade: 'HTTPUpgrade',
  xhttp: 'XHTTP',
}

export const SECURITY_LABEL: Record<SecurityKind, string> = {
  none: 'Без шифрования',
  tls: 'TLS',
  reality: 'Reality',
}

export const OUTBOUND_KIND_LABEL: Record<OutboundKind, string> = {
  freedom: 'Direct (freedom)',
  blackhole: 'Blackhole',
  proxy: 'Произвольный (JSON)',
  cascade: 'Каскад через инбаунд',
}

export const FORMAT_LABEL: Record<ClientFormat, string> = {
  html: 'HTML-страница',
  base64_uri: 'Base64 (ссылки)',
  mihomo: 'Mihomo / Clash (YAML)',
  singbox: 'sing-box (JSON)',
}

export const MATCH_LABEL: Record<MatchKind, string> = {
  exact: 'Точное совпадение',
  contains: 'Содержит',
  regex: 'Регулярное выражение',
}

export const SS_METHODS = ['aes-256-gcm', 'aes-128-gcm', 'chacha20-poly1305', 'xchacha20-poly1305'] as const
export const FINGERPRINTS = ['chrome', 'firefox', 'safari', 'ios', 'android', 'edge', 'random', 'randomized'] as const
