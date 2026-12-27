import { useState, type FormEvent } from 'react'
import { createGroup, updateGroup } from '@/api/groups'
import { keys } from '@/api/keys'
import { Field, FormError } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Checkbox, Input } from '@/components/ui/input'
import { useAllInbounds } from '@/hooks/inventory'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import type { Group } from '@/types/api'

interface Props {
  group?: Group | null
  open: boolean
  onOpenChange: (o: boolean) => void
}

export function GroupDialog({ group, open, onOpenChange }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>{open && <GroupForm key={group?.id ?? 'new'} group={group ?? null} onClose={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function GroupForm({ group, onClose }: { group: Group | null; onClose: () => void }) {
  const editing = group !== null
  const inbounds = useAllInbounds()
  const [name, setName] = useState(group?.name ?? '')
  const [description, setDescription] = useState(group?.description ?? '')
  const [selected, setSelected] = useState<string[]>([])
  const [showErrors, setShowErrors] = useState(false)
  const nameError = name.trim().length === 0 || name.trim().length > 64 ? 'Название: 1–64 символа' : null

  const save = useApiMutation(
    () =>
      group
        ? updateGroup(group.id, { name: name.trim(), description: description.trim() || null })
        : createGroup({ name: name.trim(), description: description.trim() || null, inbound_ids: selected }),
    {
      invalidate: [keys.groups],
      success: editing ? 'Группа сохранена' : 'Группа создана',
      onSuccess: onClose,
      silentError: true,
    },
  )

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (nameError) {
      setShowErrors(true)
      return
    }
    save.mutate(undefined)
  }

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>{editing ? `Группа «${group.name}»` : 'Новая группа доступа'}</DialogTitle>
        <DialogDescription>Группа — это тариф: набор серверов (инбаундов), доступных её участникам.</DialogDescription>
      </DialogHeader>
      <div className="grid gap-4">
        <Field label="Название" htmlFor="g-name" error={showErrors ? nameError : null}>
          <Input id="g-name" autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label="Описание" htmlFor="g-desc">
          <Input id="g-desc" value={description} onChange={(e) => setDescription(e.target.value)} />
        </Field>
        {!editing && (
          <Field label="Инбаунды" hint="Их можно изменить позже в матрице доступа">
            <div className="flex max-h-56 flex-col gap-1 overflow-y-auto rounded-md border p-2 text-sm">
              {inbounds.data.length === 0 && <span className="text-muted-foreground">Инбаундов пока нет</span>}
              {inbounds.data.map((i) => (
                <label key={i.id} className="flex items-center gap-2">
                  <Checkbox
                    checked={selected.includes(i.id)}
                    onChange={(e) => setSelected((s) => (e.target.checked ? [...s, i.id] : s.filter((x) => x !== i.id)))}
                  />
                  {i.nodeName} / {i.tag}
                </label>
              ))}
            </div>
          </Field>
        )}
        <FormError message={save.error ? errorMessage(save.error) : null} />
      </div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>Отмена</Button>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
      </DialogFooter>
    </form>
  )
}
