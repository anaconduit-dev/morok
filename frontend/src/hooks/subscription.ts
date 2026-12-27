import { useQuery } from '@tanstack/react-query'
import { keys } from '@/api/keys'
import * as subApi from '@/api/subscription'
import * as statsApi from '@/api/stats'

export const useSettings = () => useQuery({ queryKey: keys.settings, queryFn: subApi.getSettings })
export const useRules = () => useQuery({ queryKey: keys.rules, queryFn: subApi.listRules })

export const useOverview = () =>
  useQuery({ queryKey: keys.overview, queryFn: statsApi.overview, refetchInterval: 15_000 })
export const useDaily = (days: number) =>
  useQuery({ queryKey: keys.daily(days), queryFn: () => statsApi.trafficDaily(days), refetchInterval: 60_000 })
export const useAudit = (entityType: string | undefined, offset: number, limit: number) =>
  useQuery({
    queryKey: keys.audit(entityType, offset),
    queryFn: () => statsApi.listAudit(entityType, limit, offset),
  })
