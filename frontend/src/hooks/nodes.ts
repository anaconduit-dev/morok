import { useQuery } from '@tanstack/react-query'
import { keys } from '@/api/keys'
import * as nodesApi from '@/api/nodes'
import * as inboundsApi from '@/api/inbounds'

export const useNodes = () =>
  useQuery({ queryKey: keys.nodes, queryFn: nodesApi.listNodes, refetchInterval: 10_000 })

export const useNode = (id: string) =>
  useQuery({ queryKey: keys.node(id), queryFn: () => nodesApi.getNode(id), refetchInterval: 10_000 })

export const useXrayReleases = (enabled: boolean) =>
  useQuery({ queryKey: keys.xrayReleases, queryFn: () => nodesApi.listXrayReleases(), enabled, retry: false, staleTime: 5 * 60_000 })

export const useNodeConfig = (id: string, enabled: boolean) =>
  useQuery({ queryKey: keys.nodeConfig(id), queryFn: () => nodesApi.getNodeConfig(id), enabled, retry: false })

export const useInbounds = (nodeId: string) =>
  useQuery({ queryKey: keys.inbounds(nodeId), queryFn: () => inboundsApi.listInbounds(nodeId) })

export const useOutbounds = (nodeId: string) =>
  useQuery({ queryKey: keys.outbounds(nodeId), queryFn: () => inboundsApi.listOutbounds(nodeId) })
