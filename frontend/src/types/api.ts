// Shapes of the panel's REST API (`/api/v1`). Keep in sync with crates/control-plane.

export interface ApiErrorBody {
  error: { code: string; message: string }
}

// ----- auth / tools
export interface Me { username: string }
export interface RealityKeys { private_key: string; public_key: string; short_id: string }

// ----- nodes
export type NodeStatus = 'pending' | 'online' | 'offline' | 'degraded' | 'revoked'

export interface RoutingRule {
  inbound_tag: string[]
  domain: string[]
  ip: string[]
  outbound_tag: string
}

export interface NodeRuntime {
  agent_version: string
  xray_version: string
  xray_running: boolean
  uptime_secs: number
  last_error: string
  heartbeat_age_secs: number | null
}

export interface PanelNode {
  id: string
  name: string
  status: NodeStatus
  traffic_multiplier: number
  cert_serial: string | null
  cert_not_after: string | null
  is_cert_revoked: boolean
  routing_config: RoutingRule[]
  api_port: number
  config_version: number
  applied_config_version: number
  last_config_error: string | null
  user_sequence: number
  hostname: string | null
  os: string | null
  arch: string | null
  agent_version: string | null
  xray_version: string | null
  last_seen_at: string | null
  created_at: string
  updated_at: string
  online: boolean
  runtime: NodeRuntime | null
}

export interface Enrollment {
  token: string
  expires_in_minutes: number
  install_command: string | null
  enroll_command: string
}

export interface CreateNodeResponse { node: PanelNode; enrollment: Enrollment }
export interface NodeConfigView { revision: number; sha256: string; applied_revision: number; config: unknown }
export interface PublishResult { revision: number; changed: boolean; pushed: boolean }
export interface XrayUpdateDelivery {
  node_id: string
  /** Empty when nothing was sent (see `error`). */
  request_id: string
  delivered: boolean
  /** Release file chosen for the node's platform (GitHub mode). */
  asset?: string
  /** Why nothing was sent, e.g. no official build for the node's architecture. */
  error?: string
}
/** Without `download_url` + `sha256` the panel takes the official GitHub release asset for each node. */
export interface XrayUpdateBody { version: string; download_url?: string; sha256?: string }
export interface XrayRelease { version: string; published_at: string | null; prerelease: boolean; notes_url: string | null }
export interface XrayCatalogue { releases: XrayRelease[]; fetched_at: string; stale: boolean }

// ----- inbounds / outbounds
export type Protocol = 'vless' | 'vmess' | 'trojan' | 'shadowsocks'
export type TransportKind = 'tcp' | 'ws' | 'grpc' | 'httpupgrade' | 'xhttp'
export type SecurityKind = 'none' | 'tls' | 'reality'

export type Transport =
  | { kind: 'tcp' }
  | { kind: 'ws'; path: string; host?: string | null }
  | { kind: 'grpc'; service_name: string; multi_mode?: boolean }
  | { kind: 'httpupgrade'; path: string; host?: string | null }
  | { kind: 'xhttp'; path: string; host?: string | null; mode?: string | null }

export type Security =
  | { kind: 'none' }
  | { kind: 'tls'; server_name: string; certificate_file: string; key_file: string; alpn?: string[]; fingerprint?: string }
  | {
      kind: 'reality'
      dest: string
      server_names: string[]
      private_key?: string
      public_key?: string | null
      short_ids: string[]
      fingerprint?: string
      spider_x?: string | null
    }

export interface Inbound {
  id: string
  node_id: string
  tag: string
  protocol: Protocol
  listen_addr: string
  listen_port: number
  transport: Transport
  security: Security
  protocol_settings: Record<string, unknown>
  sniffing: boolean
  public_host: string | null
  public_port: number | null
  remark: string | null
  enabled: boolean
  created_at: string
  updated_at: string
}

export interface InboundSpec {
  tag: string
  protocol: Protocol
  listen_addr: string
  listen_port: number
  transport: Transport
  security: Security
  protocol_settings: Record<string, unknown>
  sniffing: boolean
  public_host: string | null
  public_port: number | null
  remark: string | null
  enabled: boolean
}

export type InboundPatch = Partial<Omit<InboundSpec, 'protocol'>> & { regenerate_keys?: boolean }

export type OutboundKind = 'freedom' | 'blackhole' | 'proxy' | 'cascade'

export interface Outbound {
  id: string
  node_id: string
  tag: string
  kind: OutboundKind
  settings: Record<string, unknown>
  target_inbound_id: string | null
  enabled: boolean
  created_at: string
  updated_at: string
}

export interface OutboundSpec {
  tag: string
  kind: OutboundKind
  settings: Record<string, unknown>
  target_inbound_id: string | null
  enabled: boolean
}

export type OutboundPatch = Partial<Pick<OutboundSpec, 'tag' | 'settings' | 'target_inbound_id' | 'enabled'>>

// ----- groups / users
export interface Group {
  id: string
  name: string
  description: string | null
  created_at: string
  inbound_ids: string[]
  user_count: number
}

export interface GroupSpec { name: string; description?: string | null; inbound_ids: string[] }
export interface GroupPatch { name?: string; description?: string | null; inbound_ids?: string[] }

export type UserStatus = 'active' | 'disabled' | 'expired' | 'traffic_exceeded'

export interface PanelUser {
  id: string
  username: string
  xray_email: string
  vless_uuid: string
  flow: string
  sub_token: string
  telegram_id: number | null
  traffic_limit_bytes: number
  used_bytes: number
  traffic_reset_at: string | null
  max_devices: number
  expire_at: string | null
  status: UserStatus
  note: string | null
  created_at: string
  updated_at: string
  group_ids: string[]
  sub_url: string
}

export interface UserList { items: PanelUser[]; total: number }

export interface UserSpec {
  username: string
  traffic_limit_bytes: number
  max_devices: number
  expire_at?: string | null
  expire_in_days?: number
  flow?: string
  telegram_id?: number | null
  note?: string | null
  group_ids: string[]
  vless_uuid?: string
  sub_token?: string
  password?: string
}

export interface UserPatch {
  username?: string
  traffic_limit_bytes?: number
  max_devices?: number
  expire_at?: string | null
  flow?: string
  telegram_id?: number | null
  note?: string | null
  group_ids?: string[]
  status?: 'active' | 'disabled'
}

export type BulkAction = 'reset_traffic' | 'enable' | 'disable' | 'extend' | 'delete' | 'rotate_sub_token'
export interface BulkRequest { user_ids: string[]; action: BulkAction; days?: number }
export interface BulkResult { processed: number; failed: { id: string; error: string }[] }

export interface UserQuery {
  search?: string
  status?: UserStatus | ''
  group_id?: string
  limit?: number
  offset?: number
}

// ----- subscription
export interface SubscriptionSettings {
  brand_name: string
  support_url: string | null
  app_links: Record<string, string>
  singbox_template: string | null
  mihomo_template: string | null
  profile_update_interval_h: number
  custom_headers: Record<string, string>
  updated_at: string
  defaults: { singbox_template: string; mihomo_template: string }
}

export interface SubscriptionSettingsPatch {
  brand_name?: string
  support_url?: string | null
  app_links?: Record<string, string>
  singbox_template?: string | null
  mihomo_template?: string | null
  profile_update_interval_h?: number
  custom_headers?: Record<string, string>
}

export type ClientFormat = 'html' | 'base64_uri' | 'mihomo' | 'singbox'
export type MatchKind = 'exact' | 'contains' | 'regex'

export interface UaRule {
  id: string
  priority: number
  match_kind: MatchKind
  pattern: string
  format: ClientFormat
  template: string | null
  headers: Record<string, string>
  enabled: boolean
  created_at: string
}

export interface UaRuleSpec {
  priority: number
  match_kind: MatchKind
  pattern: string
  format: ClientFormat
  template?: string | null
  headers?: Record<string, string>
  enabled: boolean
}

export type UaRulePatch = Partial<UaRuleSpec>

export interface SubscriptionPreview {
  content_type: string
  headers: [string, string][]
  body: string
}

// ----- stats / audit
export interface Overview {
  nodes: { total: number; pending: number; online: number; degraded: number; offline: number; revoked: number; connected: number }
  users: { total: number; active: number; disabled: number; expired: number; traffic_exceeded: number; online_now: number }
  traffic: { today_bytes: number; yesterday_bytes: number; month_bytes: number }
}

export interface DailyPoint { day: string; uplink_bytes: number; downlink_bytes: number; billed_bytes: number }

export interface AuditRow {
  id: number
  at: string
  actor: string
  action: string
  entity_type: string
  entity_id: string | null
  details: Record<string, unknown>
}

// ----- panel settings
export interface PanelSettings {
  sub_path: string
  /** Previous paths that still serve subscriptions. */
  sub_legacy_paths: string[]
  /** From SUB_BASE_URL (environment), read-only. */
  sub_base_url: string
  sub_url_example: string
}
export interface PanelSettingsPatch {
  /** New primary path; the previous one is kept as a legacy path by the server. */
  sub_path?: string
  /** Replaces the whole legacy list (used to remove paths). */
  sub_legacy_paths?: string[]
}
