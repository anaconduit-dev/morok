import { del, get, patch, post } from './client'
import type { Inbound, InboundPatch, InboundSpec, Outbound, OutboundPatch, OutboundSpec, RealityKeys } from '@/types/api'

export const listInbounds = (nodeId: string) => get<Inbound[]>(`/nodes/${nodeId}/inbounds`)
export const createInbound = (nodeId: string, spec: InboundSpec) => post<Inbound>(`/nodes/${nodeId}/inbounds`, spec)
export const updateInbound = (id: string, body: InboundPatch) => patch<Inbound>(`/inbounds/${id}`, body)
export const deleteInbound = (id: string) => del(`/inbounds/${id}`)

export const listOutbounds = (nodeId: string) => get<Outbound[]>(`/nodes/${nodeId}/outbounds`)
export const createOutbound = (nodeId: string, spec: OutboundSpec) => post<Outbound>(`/nodes/${nodeId}/outbounds`, spec)
export const updateOutbound = (id: string, body: OutboundPatch) => patch<Outbound>(`/outbounds/${id}`, body)
export const deleteOutbound = (id: string) => del(`/outbounds/${id}`)

// generators behind the "generate" buttons
export const genRealityKeys = () => get<RealityKeys>('/tools/reality-keys')
export const genUuid = () => get<{ uuid: string }>('/tools/uuid')
export const genShortId = (bytes = 8) => get<{ short_id: string }>(`/tools/short-id?bytes=${bytes}`)
export const genPassword = (bytes = 18) => get<{ password: string }>(`/tools/password?bytes=${bytes}`)
