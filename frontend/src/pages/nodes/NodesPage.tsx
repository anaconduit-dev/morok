import { useState } from 'react'
import { Link } from 'react-router-dom'
import { Download, Plus } from 'lucide-react'
import { PageHeader } from '@/components/common/PageHeader'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { NodeStatusBadge } from '@/components/common/StatusBadge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useNodes } from '@/hooks/nodes'
import { formatRelative, formatUptime } from '@/lib/format'
import { AddNodeDialog } from './AddNodeDialog'
import { XrayUpdateDialog } from './XrayUpdateDialog'

export function NodesPage() {
  const nodes = useNodes()
  const [adding, setAdding] = useState(false)
  const [updating, setUpdating] = useState(false)

  return (
    <>
      <PageHeader
        title="Ноды"
        description="Серверы с xray-core. Агент на ноде сам подключается к панели; порты управления наружу не открываются."
        actions={
          <>
            <Button variant="outline" onClick={() => setUpdating(true)}><Download /> Обновить Xray</Button>
            <Button onClick={() => setAdding(true)}><Plus /> Добавить ноду</Button>
          </>
        }
      />

      {nodes.error ? (
        <ErrorState error={nodes.error} onRetry={() => void nodes.refetch()} />
      ) : nodes.data && nodes.data.length === 0 ? (
        <EmptyState
          title="Нод пока нет"
          description="Добавьте ноду, выполните выданную команду на сервере — и она появится здесь."
          action={<Button onClick={() => setAdding(true)}><Plus /> Добавить ноду</Button>}
        />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Нода</TableHead>
                <TableHead>Статус</TableHead>
                <TableHead>Xray</TableHead>
                <TableHead>Агент</TableHead>
                <TableHead>Аптайм</TableHead>
                <TableHead>Множитель</TableHead>
                <TableHead>Контакт</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {nodes.isLoading && <TableSkeleton cols={7} />}
              {nodes.data?.map((n) => (
                <TableRow key={n.id}>
                  <TableCell>
                    <Link to={`/nodes/${n.id}`} className="font-medium hover:text-primary hover:underline">{n.name}</Link>
                    {n.hostname && <div className="text-xs text-muted-foreground">{n.hostname}</div>}
                    {n.last_config_error && <div className="max-w-xs truncate text-xs text-destructive" title={n.last_config_error}>{n.last_config_error}</div>}
                  </TableCell>
                  <TableCell><NodeStatusBadge status={n.status} /></TableCell>
                  <TableCell>{n.runtime?.xray_version || n.xray_version || '—'}</TableCell>
                  <TableCell>{n.runtime?.agent_version || n.agent_version || '—'}</TableCell>
                  <TableCell>{n.runtime ? formatUptime(n.runtime.uptime_secs) : '—'}</TableCell>
                  <TableCell>×{n.traffic_multiplier}</TableCell>
                  <TableCell className="text-muted-foreground">{n.online ? 'на связи' : formatRelative(n.last_seen_at)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}

      <AddNodeDialog open={adding} onOpenChange={setAdding} />
      <XrayUpdateDialog open={updating} onOpenChange={setUpdating} nodes={nodes.data ?? []} />
    </>
  )
}
