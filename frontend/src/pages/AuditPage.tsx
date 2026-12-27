import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Select } from '@/components/ui/input'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { PageHeader } from '@/components/common/PageHeader'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { useAudit } from '@/hooks/subscription'
import { formatDateTime } from '@/lib/format'

const PAGE = 50
const TYPES: [string, string][] = [
  ['', 'Все объекты'],
  ['node', 'Ноды'],
  ['inbound', 'Инбаунды'],
  ['outbound', 'Аутбаунды'],
  ['group', 'Группы'],
  ['user', 'Пользователи'],
  ['ua_rule', 'Правила User-Agent'],
  ['subscription_settings', 'Настройки подписок'],
  ['admin', 'Вход администратора'],
]

export function AuditPage() {
  const [type, setType] = useState('')
  const [page, setPage] = useState(0)
  const audit = useAudit(type || undefined, page * PAGE, PAGE)

  return (
    <>
      <PageHeader title="Журнал действий" description="Действия администратора, события нод и системные операции." />
      <div className="mb-4 max-w-xs">
        <Select
          aria-label="Тип объекта"
          value={type}
          onChange={(e) => {
            setType(e.target.value)
            setPage(0)
          }}
        >
          {TYPES.map(([v, l]) => (
            <option key={v} value={v}>{l}</option>
          ))}
        </Select>
      </div>

      {audit.error ? (
        <ErrorState error={audit.error} onRetry={() => void audit.refetch()} />
      ) : audit.data && audit.data.length === 0 && page === 0 ? (
        <EmptyState title="Записей нет" />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Время</TableHead>
                <TableHead>Кто</TableHead>
                <TableHead>Действие</TableHead>
                <TableHead>Объект</TableHead>
                <TableHead>Детали</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {audit.isLoading && <TableSkeleton cols={5} />}
              {audit.data?.map((r) => (
                <TableRow key={r.id}>
                  <TableCell className="whitespace-nowrap text-muted-foreground">{formatDateTime(r.at)}</TableCell>
                  <TableCell>{r.actor}</TableCell>
                  <TableCell><code className="text-xs">{r.action}</code></TableCell>
                  <TableCell className="max-w-48 truncate" title={r.entity_id ?? ''}>
                    {r.entity_type}{r.entity_id ? ` · ${r.entity_id.slice(0, 8)}` : ''}
                  </TableCell>
                  <TableCell className="max-w-xs truncate text-xs text-muted-foreground" title={JSON.stringify(r.details)}>
                    {Object.keys(r.details).length ? JSON.stringify(r.details) : '—'}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}

      <div className="mt-4 flex items-center justify-end gap-2">
        <Button variant="outline" size="sm" disabled={page === 0} onClick={() => setPage((p) => p - 1)}>Назад</Button>
        <span className="text-sm text-muted-foreground">Страница {page + 1}</span>
        <Button variant="outline" size="sm" disabled={!audit.data || audit.data.length < PAGE} onClick={() => setPage((p) => p + 1)}>Вперёд</Button>
      </div>
    </>
  )
}
