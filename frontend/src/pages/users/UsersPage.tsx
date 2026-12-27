import { useMemo, useState } from 'react'
import { Ban, CheckCircle2, Link2, Pencil, Plus, RotateCcw, Trash2 } from 'lucide-react'
import { keys } from '@/api/keys'
import { deleteUser, disableUser, enableUser, resetTraffic } from '@/api/users'
import { PageHeader } from '@/components/common/PageHeader'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { UserStatusBadge } from '@/components/common/StatusBadge'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Checkbox, Input, Select } from '@/components/ui/input'
import { Progress } from '@/components/ui/misc'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useGroups, useUsers } from '@/hooks/users'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useClipboard } from '@/hooks/useClipboard'
import { useConfirm } from '@/hooks/useConfirm'
import { useDebounce } from '@/hooks/useDebounce'
import { daysUntil, formatBytes, formatDate, percent } from '@/lib/format'
import { USER_STATUS_LABEL } from '@/lib/labels'
import type { PanelUser, UserStatus } from '@/types/api'
import { BulkBar } from './BulkBar'
import { UserDialog } from './UserDialog'

const PAGE_SIZE = 25
const INVALIDATE = [keys.usersAll, keys.groups, keys.overview] as const

export function UsersPage() {
  const [search, setSearch] = useState('')
  const [status, setStatus] = useState<UserStatus | ''>('')
  const [groupId, setGroupId] = useState('')
  const [page, setPage] = useState(0)
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [editing, setEditing] = useState<PanelUser | null>(null)
  const [creating, setCreating] = useState(false)

  const debounced = useDebounce(search.trim(), 300)
  const query = { search: debounced || undefined, status, group_id: groupId || undefined, limit: PAGE_SIZE, offset: page * PAGE_SIZE }
  const users = useUsers(query)
  const groups = useGroups()
  const groupName = useMemo(() => new Map((groups.data ?? []).map((g) => [g.id, g.name])), [groups.data])
  const copy = useClipboard()
  const confirm = useConfirm()

  const items = users.data?.items ?? []
  const total = users.data?.total ?? 0
  const pages = Math.max(1, Math.ceil(total / PAGE_SIZE))
  const allSelected = items.length > 0 && items.every((u) => selected.has(u.id))

  const reset = useApiMutation(resetTraffic, { invalidate: INVALIDATE, success: 'Трафик сброшен' })
  const toggle = useApiMutation((u: PanelUser) => (u.status === 'disabled' ? enableUser(u.id) : disableUser(u.id)), {
    invalidate: INVALIDATE,
    success: (u) => (u.status === 'active' ? 'Пользователь включён' : 'Пользователь отключён'),
  })
  const remove = useApiMutation(deleteUser, { invalidate: INVALIDATE, success: 'Пользователь удалён' })

  const resetFilters = () => {
    setPage(0)
    setSelected(new Set())
  }
  const toggleOne = (id: string, on: boolean) =>
    setSelected((s) => {
      const next = new Set(s)
      if (on) next.add(id)
      else next.delete(id)
      return next
    })

  return (
    <>
      <PageHeader
        title="Пользователи"
        description="Доступ определяется группами; изменения сразу применяются на нодах без перезапуска Xray."
        actions={<Button onClick={() => setCreating(true)}><Plus /> Добавить пользователя</Button>}
      />

      <div className="mb-4 grid gap-3 sm:grid-cols-[1fr_12rem_12rem]">
        <Input
          aria-label="Поиск"
          placeholder="Поиск: имя, UUID, Telegram ID"
          value={search}
          onChange={(e) => {
            setSearch(e.target.value)
            resetFilters()
          }}
        />
        <Select
          aria-label="Статус"
          value={status}
          onChange={(e) => {
            setStatus(e.target.value as UserStatus | '')
            resetFilters()
          }}
        >
          <option value="">Все статусы</option>
          {(Object.keys(USER_STATUS_LABEL) as UserStatus[]).map((s) => <option key={s} value={s}>{USER_STATUS_LABEL[s]}</option>)}
        </Select>
        <Select
          aria-label="Группа"
          value={groupId}
          onChange={(e) => {
            setGroupId(e.target.value)
            resetFilters()
          }}
        >
          <option value="">Все группы</option>
          {groups.data?.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
        </Select>
      </div>

      {users.error ? (
        <ErrorState error={users.error} onRetry={() => void users.refetch()} />
      ) : users.data && items.length === 0 ? (
        <EmptyState
          title={debounced || status || groupId ? 'Никого не найдено' : 'Пользователей пока нет'}
          description={debounced || status || groupId ? 'Измените условия поиска.' : 'Создайте группу доступа и добавьте первого пользователя.'}
          action={!debounced && !status && !groupId ? <Button onClick={() => setCreating(true)}><Plus /> Добавить пользователя</Button> : undefined}
        />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead className="w-8">
                  <Checkbox
                    aria-label="Выбрать всех на странице"
                    checked={allSelected}
                    onChange={(e) =>
                      setSelected((s) => {
                        const next = new Set(s)
                        for (const u of items) {
                          if (e.target.checked) next.add(u.id)
                          else next.delete(u.id)
                        }
                        return next
                      })
                    }
                  />
                </TableHead>
                <TableHead>Пользователь</TableHead>
                <TableHead>Статус</TableHead>
                <TableHead>Группы</TableHead>
                <TableHead className="min-w-44">Трафик</TableHead>
                <TableHead>Действует до</TableHead>
                <TableHead className="text-right">Действия</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {users.isLoading && <TableSkeleton cols={7} rows={8} />}
              {items.map((u) => {
                const days = daysUntil(u.expire_at)
                const pct = percent(u.used_bytes, u.traffic_limit_bytes)
                return (
                  <TableRow key={u.id} data-selected={selected.has(u.id)}>
                    <TableCell><Checkbox aria-label={`Выбрать ${u.username}`} checked={selected.has(u.id)} onChange={(e) => toggleOne(u.id, e.target.checked)} /></TableCell>
                    <TableCell>
                      <button type="button" className="font-medium hover:text-primary hover:underline" onClick={() => setEditing(u)}>{u.username}</button>
                      {u.telegram_id !== null && <div className="text-xs text-muted-foreground">tg {u.telegram_id}</div>}
                    </TableCell>
                    <TableCell><UserStatusBadge status={u.status} /></TableCell>
                    <TableCell>
                      <div className="flex max-w-48 flex-wrap gap-1">
                        {u.group_ids.length === 0 && <span className="text-xs text-warning">нет групп</span>}
                        {u.group_ids.map((g) => <Badge key={g} variant="outline">{groupName.get(g) ?? '…'}</Badge>)}
                      </div>
                    </TableCell>
                    <TableCell>
                      {u.traffic_limit_bytes > 0 ? (
                        <>
                          <Progress value={pct} tone={pct >= 100 ? 'destructive' : pct >= 90 ? 'warning' : 'default'} />
                          <div className="mt-1 text-xs text-muted-foreground">{formatBytes(u.used_bytes)} из {formatBytes(u.traffic_limit_bytes)}</div>
                        </>
                      ) : (
                        <span className="text-sm">{formatBytes(u.used_bytes)} <span className="text-xs text-muted-foreground">без лимита</span></span>
                      )}
                    </TableCell>
                    <TableCell>
                      {u.expire_at ? (
                        <>
                          {formatDate(u.expire_at)}
                          {days !== null && days >= 0 && days <= 7 && <div className="text-xs text-warning">осталось {days} дн.</div>}
                        </>
                      ) : (
                        <span className="text-muted-foreground">бессрочно</span>
                      )}
                    </TableCell>
                    <TableCell className="whitespace-nowrap text-right">
                      <Button variant="ghost" size="icon" title="Копировать ссылку подписки" aria-label="Копировать ссылку подписки" onClick={() => void copy(u.sub_url, 'Ссылка подписки скопирована')}><Link2 /></Button>
                      <Button variant="ghost" size="icon" title="Изменить" aria-label="Изменить" onClick={() => setEditing(u)}><Pencil /></Button>
                      <Button variant="ghost" size="icon" title="Сбросить трафик" aria-label="Сбросить трафик" disabled={reset.isPending} onClick={() => reset.mutate(u.id)}><RotateCcw /></Button>
                      {u.status === 'disabled' ? (
                        <Button variant="ghost" size="icon" title="Включить" aria-label="Включить" disabled={toggle.isPending} onClick={() => toggle.mutate(u)}><CheckCircle2 /></Button>
                      ) : (
                        <Button variant="ghost" size="icon" title="Отключить" aria-label="Отключить" disabled={toggle.isPending || u.status !== 'active'} onClick={() => toggle.mutate(u)}><Ban /></Button>
                      )}
                      <Button
                        variant="ghost"
                        size="icon"
                        title="Удалить"
                        aria-label="Удалить"
                        onClick={async () => {
                          const ok = await confirm({
                            title: `Удалить пользователя «${u.username}»?`,
                            description: 'Доступ пропадёт со всех нод немедленно, ссылка подписки перестанет работать. Действие необратимо.',
                            confirmLabel: 'Удалить',
                            destructive: true,
                          })
                          if (ok) remove.mutate(u.id)
                        }}
                      >
                        <Trash2 />
                      </Button>
                    </TableCell>
                  </TableRow>
                )
              })}
            </TableBody>
          </Table>
        </Card>
      )}

      <div className="mt-4 flex items-center justify-between gap-2 text-sm text-muted-foreground">
        <span>Всего: {total}</span>
        <div className="flex items-center gap-2">
          <Button variant="outline" size="sm" disabled={page === 0} onClick={() => setPage((p) => p - 1)}>Назад</Button>
          <span>{page + 1} / {pages}</span>
          <Button variant="outline" size="sm" disabled={page + 1 >= pages} onClick={() => setPage((p) => p + 1)}>Вперёд</Button>
        </div>
      </div>

      {selected.size > 0 && <BulkBar selected={[...selected]} onClear={() => setSelected(new Set())} />}

      <UserDialog open={creating} onOpenChange={setCreating} />
      <UserDialog user={editing} open={editing !== null} onOpenChange={(o) => !o && setEditing(null)} />
    </>
  )
}
