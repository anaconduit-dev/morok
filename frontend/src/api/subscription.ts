import { del, get, patch, post, qs } from './client'
import type {
  SubscriptionPreview, SubscriptionSettings, SubscriptionSettingsPatch, UaRule, UaRulePatch, UaRuleSpec,
} from '@/types/api'

export const getSettings = () => get<SubscriptionSettings>('/subscription/settings')
export const updateSettings = (body: SubscriptionSettingsPatch) => patch<SubscriptionSettings>('/subscription/settings', body)
export const validateTemplate = (format: 'mihomo' | 'singbox', template: string) =>
  post<{ ok: boolean }>('/subscription/validate-template', { format, template })

export const listRules = () => get<UaRule[]>('/subscription/ua-rules')
export const createRule = (spec: UaRuleSpec) => post<UaRule>('/subscription/ua-rules', spec)
export const updateRule = (id: string, body: UaRulePatch) => patch<UaRule>(`/subscription/ua-rules/${id}`, body)
export const deleteRule = (id: string) => del(`/subscription/ua-rules/${id}`)

export const preview = (userId: string, format?: string, userAgent?: string) =>
  get<SubscriptionPreview>(`/subscription/preview${qs({ user_id: userId, format, user_agent: userAgent })}`)
