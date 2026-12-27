import { useMemo, useState } from 'react'
import { Pencil, Plus, Save, Trash2, Undo2 } from 'lucide-react'
import { deleteGroup, updateGroup } from '@/api/groups'
import { keys } from '@/api/keys'
import { PageHeader } from '@/components/common/PageHeader'
import { BlockSkeleton, EmptyState, ErrorState } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/input'
import { useAllInbounds, type InboundRef } from '@/hooks/inventory'
import { useGroups } from '@/hooks/users'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { PROTOCOL_LABEL } from '@/lib/labels'
import type { Group } from '@/types/api'
import { GroupDialog } from './GroupDialog'

const sameSet = (a: string[], b: string[]) => a.length === b.length && a.every((x) => b.includes(x))

export function GroupsPage() {
  const groups = useGroups()
  const inbounds = useAllInbounds()
  const confirm = useConfirm()
  // Unsaved changes per group (group id -> staged inbound ids). Saving resyncs the affected nodes,
  // so edits are staged and applied explicitly instead of on every click.
  const [edits, setEdits] = useState<Record<string, string[]>>({})
  const [creating, setCreating] = useState(false)
  const [renaming, setRenaming] = useState<Group | null>(null)

  const columns = useMemo(() => {
    const byNode = new Map<string, { name: string; items: InboundRef[] }>()
    for (const i of inbounds.data) {
      const entry = byNode.get(i.node_id) ?? { name: i.nodeName, items: [] }
      entry.items.push(i)
      byNode.set(i.node_id, entry)
    }
    return [...byNode.values()]
  }, [inbounds.data])

  const save = useApiMutation((v: { id: string; inbound_ids: string[] }) => updateGroup(v.id, { inbound_ids: v.inbound_ids }), {
    invalidate: [keys.groups, keys.usersAll],
    success: 'Группа сохранена, доступ на нодах обновляется',
    onSuccess: (_g, v) =>
      setEdits((e) => {
        const next = { ...e }
        delete next[v.id]
        return next
      }),
  })
  const remove = useApiMutation(deleteGroup, { invalidate: [keys.groups, keys.usersAll], success: 'Группа удалена' })

  const current = (g: Group) => edits[g.id] ?? g.inbound_ids
  const toggle = (g: Group, inboundId: string, on: boolean) => {
    const base = current(g)
    const next = on ? [...base, inboundId] : base.filter((x) => x !== inboundId)
    setEdits((e) => {
      const copy = { ...e }
      if (sameSet(next, g.inbound_ids)) delete copy[g.id]
      else copy[g.id] = next
      return copy
    })
  }

  const loading = groups.isLoading || inbounds.loading
  const error = groups.error ?? inbounds.error

  return (
    <>
      <PageHeader
        title="Группы доступа"
        description="Матрица «группа ↔ инбаунд». Отметьте, к каким серверам имеет доступ каждая группа, и сохраните строку."
        actions={<Button onClick={() => setCreating(true)}><Plus /> Новая группа</Button>}
      />

      {error ? (
        <ErrorState error={error} onRetry={() => void groups.refetch()} />
      ) : loading ? (
        <BlockSkeleton className="h-56" />
      ) : groups.data && groups.data.length === 0 ? (
        <EmptyState title="Групп пока нет" description="Создайте группу (тариф) и выберите, какие серверы ей доступны." action={<Button onClick={() => setCreating(true)}><Plus /> Новая группа</Button>} />
      ) : inbounds.data.length === 0 ? (
        <EmptyState title="Нет инбаундов" description="Сначала создайте инбаунды на нодах — затем их можно раздавать группам." />
      ) : (
        <Card className="overflow-x-auto">
          <table className="w-full border-collapse text-sm">
            <thead>
              <tr className="border-b">
                <th rowSpan={2} className="sticky left-0 z-10 min-w-52 bg-card px-3 py-2 text-left align-bottom text-xs font-medium uppercase tracking-wide text-muted-foreground">Группа</th>
                {columns.map((c) => (
                  <th key={c.name} colSpan={c.items.length} className="border-l px-3 py-2 text-center text-xs font-semibold">{c.name}</th>
                ))}
                <th rowSpan={2} className="border-l px-3 py-2" />
              </tr>
              <tr className="border-b">
                {columns.flatMap((c) =>
                  c.items.map((i, idx) => (
                    <th key={i.id} className={`px-3 py-2 text-center text-xs font-normal ${idx === 0 ? 'border-l' : ''}`} title={`${i.tag} · порт ${i.listen_port}`}>
                      <div className={i.enabled ? '' : 'opacity-50'}>{i.tag}</div>
                      <div className="text-[10px] text-muted-foreground">{PROTOCOL_LABEL[i.protocol]}</div>
                    </th>
                  )),
                )}
              </tr>
            </thead>
            <tbody>
              {groups.data?.map((g) => {
                const dirty = g.id in edits
                const set = current(g)
                return (
                  <tr key={g.id} className={`border-b last:border-0 ${dirty ? 'bg-primary/5' : ''}`}>
                    <td className="sticky left-0 z-10 bg-card px-3 py-2">
                      <div className="font-medium">{g.name}</div>
                      <div className="text-xs text-muted-foreground">{g.description || '—'} · польз.: {g.user_count}</div>
                    </td>
                    {columns.flatMap((c) =>
                      c.items.map((i, idx) => (
                        <td key={i.id} className={`px-3 py-2 text-center ${idx === 0 ? 'border-l' : ''}`}>
                          <Checkbox
                            aria-label={`${g.name}: ${i.nodeName} / ${i.tag}`}
                            checked={set.includes(i.id)}
                            onChange={(e) => toggle(g, i.id, e.target.checked)}
                          />
                        </td>
                      )),
                    )}
                    <td className="whitespace-nowrap border-l px-3 py-2 text-right">
                      {dirty && (
                        <>
                          <Badge variant="default" className="mr-2">не сохранено</Badge>
                          <Button size="sm" disabled={save.isPending} onClick={() => save.mutate({ id: g.id, inbound_ids: edits[g.id] })}><Save /> Сохранить</Button>
                          <Button size="icon" variant="ghost" aria-label="Отменить изменения" onClick={() => setEdits((e) => { const c = { ...e }; delete c[g.id]; return c })}><Undo2 /></Button>
                        </>
                      )}
                      {!dirty && (
                        <>
                          <Button size="icon" variant="ghost" aria-label="Переименовать" onClick={() => setRenaming(g)}><Pencil /></Button>
                          <Button
                            size="icon"
                            variant="ghost"
                            aria-label="Удалить группу"
                            onClick={async () => {
                              const ok = await confirm({
                                title: `Удалить группу «${g.name}»?`,
                                description: g.user_count > 0 ? `В ней ${g.user_count} польз.: они потеряют доступ к серверам группы (если не состоят в других группах).` : 'Группа пуста.',
                                confirmLabel: 'Удалить',
                                destructive: true,
                              })
                              if (ok) remove.mutate(g.id)
                            }}
                          >
                            <Trash2 />
                          </Button>
                        </>
                      )}
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </Card>
      )}

      <GroupDialog open={creating} onOpenChange={setCreating} />
      <GroupDialog group={renaming} open={renaming !== null} onOpenChange={(o) => !o && setRenaming(null)} />
    </>
  )
}
