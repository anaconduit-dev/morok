import { useMemo } from 'react'
import { useQueries } from '@tanstack/react-query'
import { keys } from '@/api/keys'
import { listInbounds } from '@/api/inbounds'
import type { Inbound } from '@/types/api'
import { useNodes } from './nodes'

export interface InboundRef extends Inbound {
  nodeName: string
}

/** Every inbound of every node (the API lists them per node), for pickers and the access matrix. */
export function useAllInbounds() {
  const nodes = useNodes()
  const list = nodes.data ?? []
  const results = useQueries({
    queries: list.map((n) => ({ queryKey: keys.inbounds(n.id), queryFn: () => listInbounds(n.id) })),
  })
  const loading = nodes.isLoading || results.some((r) => r.isLoading)
  const error = nodes.error ?? results.find((r) => r.error)?.error ?? null

  const data = useMemo<InboundRef[]>(
    () =>
      list.flatMap((n, i) => (results[i]?.data ?? []).map((inb) => ({ ...inb, nodeName: n.name }))),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [nodes.data, ...results.map((r) => r.data)],
  )
  return { data, nodes: list, loading, error }
}
