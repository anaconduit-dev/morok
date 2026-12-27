import type { UserQuery } from '@/types/api'

// TanStack Query keys, in one place so mutations can invalidate precisely.
export const keys = {
  me: ['me'] as const,
  overview: ['stats', 'overview'] as const,
  daily: (days: number) => ['stats', 'daily', days] as const,
  nodes: ['nodes'] as const,
  xrayReleases: ['xray', 'releases'] as const,
  node: (id: string) => ['nodes', id] as const,
  nodeConfig: (id: string) => ['nodes', id, 'config'] as const,
  inbounds: (nodeId: string) => ['nodes', nodeId, 'inbounds'] as const,
  outbounds: (nodeId: string) => ['nodes', nodeId, 'outbounds'] as const,
  groups: ['groups'] as const,
  users: (q: UserQuery) => ['users', q] as const,
  usersAll: ['users'] as const,
  settings: ['subscription', 'settings'] as const,
  panelSettings: ['panel', 'settings'] as const,
  rules: ['subscription', 'rules'] as const,
  audit: (entityType: string | undefined, offset: number) => ['audit', entityType ?? '', offset] as const,
}
