import { Link } from 'react-router-dom'
import { Activity, HardDrive, Server, Users } from 'lucide-react'
import type { ReactNode } from 'react'
import { BarChart } from '@/components/common/BarChart'
import { PageHeader } from '@/components/common/PageHeader'
import { BlockSkeleton, EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { NodeStatusBadge } from '@/components/common/StatusBadge'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useNodes } from '@/hooks/nodes'
import { useDaily, useOverview } from '@/hooks/subscription'
import { formatBytes, formatRelative, formatUptime } from '@/lib/format'

function StatCard({ title, icon, value, hint }: { title: string; icon: ReactNode; value: ReactNode; hint?: ReactNode }) {
  return (
    <Card>
      <CardHeader className="flex-row items-center justify-between">
        <CardTitle>{title}</CardTitle>
        <span className="text-muted-foreground">{icon}</span>
      </CardHeader>
      <CardContent>
        <div className="text-2xl font-semibold">{value}</div>
        {hint && <div className="mt-1 text-xs text-muted-foreground">{hint}</div>}
      </CardContent>
    </Card>
  )
}

export function DashboardPage() {
  const overview = useOverview()
  const nodes = useNodes()
  const daily = useDaily(30)
  const o = overview.data

  return (
    <>
      <PageHeader title="Дашборд" description="Состояние нод, пользователей и трафика. Данные обновляются автоматически." />

      {overview.error ? (
        <ErrorState error={overview.error} onRetry={() => void overview.refetch()} />
      ) : (
        <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
          {o ? (
            <>
              <StatCard
                title="Ноды в сети"
                icon={<Server className="size-4" />}
                value={`${o.nodes.online} / ${o.nodes.total}`}
                hint={`Проблемы: ${o.nodes.degraded} · не в сети: ${o.nodes.offline} · подключено: ${o.nodes.connected}`}
              />
              <StatCard
                title="Пользователи"
                icon={<Users className="size-4" />}
                value={`${o.users.active} / ${o.users.total}`}
                hint={`Истекли: ${o.users.expired} · лимит: ${o.users.traffic_exceeded} · отключены: ${o.users.disabled}`}
              />
              <StatCard
                title="Онлайн сейчас"
                icon={<Activity className="size-4" />}
                value={o.users.online_now}
                hint="Пользователи с активными IP за последние 5 минут"
              />
              <StatCard
                title="Трафик сегодня (UTC)"
                icon={<HardDrive className="size-4" />}
                value={formatBytes(o.traffic.today_bytes)}
                hint={`Вчера: ${formatBytes(o.traffic.yesterday_bytes)} · месяц: ${formatBytes(o.traffic.month_bytes)}`}
              />
            </>
          ) : (
            Array.from({ length: 4 }, (_, i) => <BlockSkeleton key={i} className="h-28" />)
          )}
        </div>
      )}

      <Card className="mt-6">
        <CardHeader>
          <CardTitle>Трафик за 30 дней (с учётом множителей нод)</CardTitle>
        </CardHeader>
        <CardContent>
          {daily.isLoading ? (
            <BlockSkeleton className="h-40" />
          ) : daily.error ? (
            <ErrorState error={daily.error} onRetry={() => void daily.refetch()} />
          ) : daily.data && daily.data.length > 0 ? (
            <BarChart data={daily.data} />
          ) : (
            <p className="py-8 text-center text-sm text-muted-foreground">Пока нет данных о трафике</p>
          )}
        </CardContent>
      </Card>

      <h2 className="mb-3 mt-8 text-lg font-semibold">Ноды</h2>
      {nodes.error ? (
        <ErrorState error={nodes.error} onRetry={() => void nodes.refetch()} />
      ) : nodes.data && nodes.data.length === 0 ? (
        <EmptyState
          title="Нод пока нет"
          description="Добавьте первую ноду — панель выдаст команду установки агента."
          action={<Link className="text-primary underline" to="/nodes">Перейти к нодам</Link>}
        />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Нода</TableHead>
                <TableHead>Статус</TableHead>
                <TableHead>Xray</TableHead>
                <TableHead>Аптайм</TableHead>
                <TableHead>Множитель</TableHead>
                <TableHead>Последний контакт</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {nodes.isLoading && <TableSkeleton cols={6} />}
              {nodes.data?.map((n) => (
                <TableRow key={n.id}>
                  <TableCell>
                    <Link className="font-medium hover:text-primary hover:underline" to={`/nodes/${n.id}`}>{n.name}</Link>
                    {n.last_config_error && (
                      <div className="mt-0.5 max-w-md truncate text-xs text-destructive" title={n.last_config_error}>
                        Конфиг отклонён: {n.last_config_error}
                      </div>
                    )}
                  </TableCell>
                  <TableCell><NodeStatusBadge status={n.status} /></TableCell>
                  <TableCell>{n.runtime?.xray_version || n.xray_version || '—'}</TableCell>
                  <TableCell>{n.runtime ? formatUptime(n.runtime.uptime_secs) : '—'}</TableCell>
                  <TableCell>×{n.traffic_multiplier}</TableCell>
                  <TableCell className="text-muted-foreground">{n.online ? 'на связи' : formatRelative(n.last_seen_at)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}
    </>
  )
}
