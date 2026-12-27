import { get, qs } from './client'
import type { AuditRow, DailyPoint, Overview } from '@/types/api'

export const overview = () => get<Overview>('/stats/overview')
export const trafficDaily = (days: number) => get<DailyPoint[]>(`/stats/traffic-daily${qs({ days })}`)
export const listAudit = (entityType: string | undefined, limit: number, offset: number) =>
  get<AuditRow[]>(`/audit${qs({ entity_type: entityType, limit, offset })}`)
