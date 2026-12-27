import { Badge } from '@/components/ui/badge'
import { NODE_STATUS_LABEL, USER_STATUS_LABEL } from '@/lib/labels'
import type { NodeStatus, UserStatus } from '@/types/api'

const NODE_VARIANT = {
  online: 'success',
  degraded: 'warning',
  offline: 'secondary',
  pending: 'default',
  revoked: 'destructive',
} as const

const USER_VARIANT = {
  active: 'success',
  disabled: 'secondary',
  expired: 'destructive',
  traffic_exceeded: 'warning',
} as const

export function NodeStatusBadge({ status }: { status: NodeStatus }) {
  return <Badge variant={NODE_VARIANT[status]}>{NODE_STATUS_LABEL[status]}</Badge>
}

export function UserStatusBadge({ status }: { status: UserStatus }) {
  return <Badge variant={USER_VARIANT[status]}>{USER_STATUS_LABEL[status]}</Badge>
}
