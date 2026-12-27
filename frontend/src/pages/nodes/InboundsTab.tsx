import { useState } from 'react'
import { Pencil, Plus, Trash2 } from 'lucide-react'
import { deleteInbound } from '@/api/inbounds'
import { keys } from '@/api/keys'
import { CopyButton } from '@/components/common/CopyButton'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useInbounds } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { PROTOCOL_LABEL, SECURITY_LABEL, TRANSPORT_LABEL } from '@/lib/labels'
import type { Inbound } from '@/types/api'
import { InboundDialog } from './InboundDialog'

export function InboundsTab({ nodeId }: { nodeId: string }) {
  const inbounds = useInbounds(nodeId)
  const confirm = useConfirm()
  const [editing, setEditing] = useState<Inbound | null>(null)
  const [creating, setCreating] = useState(false)

  const remove = useApiMutation(deleteInbound, {
    invalidate: [keys.inbounds(nodeId), keys.nodeConfig(nodeId), keys.node(nodeId), keys.groups],
    success: 'Инбаунд удалён',
  })

  const onDelete = async (i: Inbound) => {
    const ok = await confirm({
      title: `Удалить инбаунд «${i.tag}»?`,
      description: 'Он исчезнет из конфигурации ноды и из всех групп доступа; пользователи потеряют доступ к этому серверу. Если инбаунд — цель каскада, удаление будет отклонено.',
      confirmLabel: 'Удалить',
      destructive: true,
    })
    if (ok) remove.mutate(i.id)
  }

  const publicAddr = (i: Inbound) =>
    i.public_host ? `${i.public_host}:${i.public_port ?? i.listen_port}` : <span className="text-warning">не задан</span>

  return (
    <>
      <div className="mb-3 flex justify-end">
        <Button onClick={() => setCreating(true)}><Plus /> Добавить инбаунд</Button>
      </div>

      {inbounds.error ? (
        <ErrorState error={inbounds.error} onRetry={() => void inbounds.refetch()} />
      ) : inbounds.data && inbounds.data.length === 0 ? (
        <EmptyState
          title="Инбаундов нет"
          description="Создайте инбаунд (например VLESS + Reality), затем дайте к нему доступ через группу."
          action={<Button onClick={() => setCreating(true)}><Plus /> Добавить инбаунд</Button>}
        />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Тег</TableHead>
                <TableHead>Протокол</TableHead>
                <TableHead>Транспорт / шифрование</TableHead>
                <TableHead>Порт</TableHead>
                <TableHead>Публичный адрес</TableHead>
                <TableHead>Статус</TableHead>
                <TableHead className="text-right">Действия</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {inbounds.isLoading && <TableSkeleton cols={7} />}
              {inbounds.data?.map((i) => (
                <TableRow key={i.id}>
                  <TableCell>
                    <div className="font-medium">{i.tag}</div>
                    {i.remark && <div className="text-xs text-muted-foreground">{i.remark}</div>}
                  </TableCell>
                  <TableCell><Badge variant="outline">{PROTOCOL_LABEL[i.protocol]}</Badge></TableCell>
                  <TableCell>
                    <div className="flex flex-wrap items-center gap-1">
                      <Badge>{TRANSPORT_LABEL[i.transport.kind]}</Badge>
                      <Badge variant={i.security.kind === 'none' ? 'warning' : 'success'}>{SECURITY_LABEL[i.security.kind]}</Badge>
                      {i.security.kind === 'reality' && i.security.public_key && (
                        <span className="inline-flex items-center text-xs text-muted-foreground">
                          pbk <CopyButton value={i.security.public_key} title="Копировать публичный ключ" label="Публичный ключ скопирован" />
                        </span>
                      )}
                    </div>
                  </TableCell>
                  <TableCell>{i.listen_port}</TableCell>
                  <TableCell className="text-sm">{publicAddr(i)}</TableCell>
                  <TableCell><Badge variant={i.enabled ? 'success' : 'secondary'}>{i.enabled ? 'Включён' : 'Выключен'}</Badge></TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon" aria-label="Изменить" onClick={() => setEditing(i)}><Pencil /></Button>
                    <Button variant="ghost" size="icon" aria-label="Удалить" onClick={() => void onDelete(i)}><Trash2 /></Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}

      <InboundDialog nodeId={nodeId} open={creating} onOpenChange={setCreating} />
      <InboundDialog nodeId={nodeId} inbound={editing} open={editing !== null} onOpenChange={(o) => !o && setEditing(null)} />
    </>
  )
}
