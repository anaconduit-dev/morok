import { del, get, patch, post, qs } from './client'
import type {
  XrayCatalogue,
  CreateNodeResponse, Enrollment, NodeConfigView, PanelNode, PublishResult, RoutingRule, XrayUpdateBody,
  XrayUpdateDelivery,
} from '@/types/api'

export const listNodes = () => get<PanelNode[]>('/nodes')
export const getNode = (id: string) => get<PanelNode>(`/nodes/${id}`)
export const createNode = (name: string, traffic_multiplier: number) =>
  post<CreateNodeResponse>('/nodes', { name, traffic_multiplier })
export const updateNode = (
  id: string,
  body: { name?: string; traffic_multiplier?: number; api_port?: number; routing_config?: RoutingRule[] },
) => patch<PanelNode>(`/nodes/${id}`, body)
export const deleteNode = (id: string) => del(`/nodes/${id}`)
export const newEnrollmentToken = (id: string) => post<{ enrollment: Enrollment }>(`/nodes/${id}/enrollment-token`)
export const revokeNode = (id: string) => post<void>(`/nodes/${id}/revoke`)
export const getNodeConfig = (id: string) => get<NodeConfigView>(`/nodes/${id}/config`)
export const publishNode = (id: string, force = false) =>
  post<PublishResult>(`/nodes/${id}/publish${qs({ force: force ? 'true' : undefined })}`)
export const updateXrayOnNode = (id: string, body: XrayUpdateBody) =>
  post<XrayUpdateDelivery[]>(`/nodes/${id}/xray/update`, body)
export const updateXrayBulk = (body: XrayUpdateBody & { node_ids?: string[] }) =>
  post<XrayUpdateDelivery[]>('/nodes/xray/update', body)

/** Xray-core versions on GitHub (cached by the panel; `refresh` asks GitHub again). */
export const listXrayReleases = (refresh = false) =>
  get<XrayCatalogue>(`/xray/releases${qs({ refresh: refresh ? 'true' : undefined })}`)

/** Restart the Xray process on the node (the outcome is reported asynchronously and audited). */
export const restartXray = (id: string) => post<{ request_id: string; delivered: boolean }>(`/nodes/${id}/xray/restart`)
