import { useState } from 'react'
import { Pencil, Plus, Trash2 } from 'lucide-react'
import { deleteOutbound } from '@/api/inbounds'
import { keys } from '@/api/keys'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useAllInbounds } from '@/hooks/inventory'
import { useOutbounds } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { OUTBOUND_KIND_LABEL } from '@/lib/labels'
import type { Outbound } from '@/types/api'
import { OutboundDialog } from './OutboundDialog'

export function OutboundsTab({ nodeId }: { nodeId: string }) {
  const outbounds = useOutbounds(nodeId)
  const all = useAllInbounds()
  const confirm = useConfirm()
  const [editing, setEditing] = useState<Outbound | null>(null)
  const [creating, setCreating] = useState(false)

  const remove = useApiMutation(deleteOutbound, {
    invalidate: [keys.outbounds(nodeId), keys.nodeConfig(nodeId), keys.node(nodeId)],
    success: 'Аутбаунд удалён',
  })

  const onDelete = async (o: Outbound) => {
    const ok = await confirm({
      title: `Удалить аутбаунд «${o.tag}»?`,
      description: 'Если на него ссылается правило маршрутизации, удаление будет отклонено — сначала измените правила.',
      confirmLabel: 'Удалить',
      destructive: true,
    })
    if (ok) remove.mutate(o.id)
  }

  const targetLabel = (o: Outbound) => {
    if (!o.target_inbound_id) return '—'
    const t = all.data.find((i) => i.id === o.target_inbound_id)
    return t ? `${t.nodeName} / ${t.tag}` : o.target_inbound_id.slice(0, 8)
  }

  return (
    <>
      <div className="mb-3 flex items-center justify-between gap-3">
        <p className="text-sm text-muted-foreground">
          Встроенные <code>direct</code> и <code>block</code> есть всегда. Здесь — каскады и произвольные исходящие подключения.
        </p>
        <Button onClick={() => setCreating(true)}><Plus /> Добавить</Button>
      </div>

      {outbounds.error ? (
        <ErrorState error={outbounds.error} onRetry={() => void outbounds.refetch()} />
      ) : outbounds.data && outbounds.data.length === 0 ? (
        <EmptyState title="Своих аутбаундов нет" description="Добавьте каскад, чтобы вести трафик через другую ноду." />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Тег</TableHead>
                <TableHead>Тип</TableHead>
                <TableHead>Цель</TableHead>
                <TableHead>Статус</TableHead>
                <TableHead className="text-right">Действия</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {outbounds.isLoading && <TableSkeleton cols={5} />}
              {outbounds.data?.map((o) => (
                <TableRow key={o.id}>
                  <TableCell className="font-medium">{o.tag}</TableCell>
                  <TableCell><Badge variant="outline">{OUTBOUND_KIND_LABEL[o.kind]}</Badge></TableCell>
                  <TableCell>{targetLabel(o)}</TableCell>
                  <TableCell><Badge variant={o.enabled ? 'success' : 'secondary'}>{o.enabled ? 'Включён' : 'Выключен'}</Badge></TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon" aria-label="Изменить" onClick={() => setEditing(o)}><Pencil /></Button>
                    <Button variant="ghost" size="icon" aria-label="Удалить" onClick={() => void onDelete(o)}><Trash2 /></Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}

      <OutboundDialog nodeId={nodeId} open={creating} onOpenChange={setCreating} />
      <OutboundDialog nodeId={nodeId} outbound={editing} open={editing !== null} onOpenChange={(o) => !o && setEditing(null)} />
    </>
  )
}
