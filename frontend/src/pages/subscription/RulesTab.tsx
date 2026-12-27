import { useState } from 'react'
import { Pencil, Plus, Trash2 } from 'lucide-react'
import { keys } from '@/api/keys'
import { deleteRule, updateRule } from '@/api/subscription'
import { EmptyState, ErrorState, TableSkeleton } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Switch } from '@/components/ui/input'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useRules } from '@/hooks/subscription'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { FORMAT_LABEL, MATCH_LABEL } from '@/lib/labels'
import type { UaRule } from '@/types/api'
import { RuleDialog } from './RuleDialog'

export function RulesTab() {
  const rules = useRules()
  const confirm = useConfirm()
  const [editing, setEditing] = useState<UaRule | null>(null)
  const [creating, setCreating] = useState(false)

  const toggle = useApiMutation((r: UaRule) => updateRule(r.id, { enabled: !r.enabled }), { invalidate: [keys.rules] })
  const remove = useApiMutation(deleteRule, { invalidate: [keys.rules], success: 'Правило удалено' })

  return (
    <>
      <div className="mb-3 flex items-center justify-between gap-3">
        <p className="max-w-2xl text-sm text-muted-foreground">
          Без правил формат выбирается автоматически по User-Agent и Accept. Правила позволяют переопределить формат, шаблон и заголовки для конкретных клиентов.
        </p>
        <Button onClick={() => setCreating(true)}><Plus /> Добавить правило</Button>
      </div>

      {rules.error ? (
        <ErrorState error={rules.error} onRetry={() => void rules.refetch()} />
      ) : rules.data && rules.data.length === 0 ? (
        <EmptyState title="Правил нет" description="Используется автоопределение клиента." />
      ) : (
        <Card>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Приоритет</TableHead>
                <TableHead>Условие</TableHead>
                <TableHead>Формат</TableHead>
                <TableHead>Заголовки</TableHead>
                <TableHead>Вкл.</TableHead>
                <TableHead className="text-right">Действия</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rules.isLoading && <TableSkeleton cols={6} />}
              {rules.data?.map((r) => (
                <TableRow key={r.id}>
                  <TableCell>{r.priority}</TableCell>
                  <TableCell>
                    <div className="text-xs text-muted-foreground">{MATCH_LABEL[r.match_kind]}</div>
                    <code className="text-xs">{r.pattern}</code>
                  </TableCell>
                  <TableCell>
                    <Badge variant="outline">{FORMAT_LABEL[r.format]}</Badge>
                    {r.template && <Badge className="ml-1">свой шаблон</Badge>}
                  </TableCell>
                  <TableCell>{Object.keys(r.headers).length || '—'}</TableCell>
                  <TableCell><Switch checked={r.enabled} onCheckedChange={() => toggle.mutate(r)} aria-label="Включено" /></TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon" aria-label="Изменить" onClick={() => setEditing(r)}><Pencil /></Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label="Удалить"
                      onClick={async () => {
                        if (await confirm({ title: 'Удалить правило?', description: `«${r.pattern}»`, confirmLabel: 'Удалить', destructive: true })) remove.mutate(r.id)
                      }}
                    >
                      <Trash2 />
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      )}

      <RuleDialog open={creating} onOpenChange={setCreating} />
      <RuleDialog rule={editing} open={editing !== null} onOpenChange={(o) => !o && setEditing(null)} />
    </>
  )
}
