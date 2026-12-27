import { useState, type FormEvent } from 'react'
import { Link } from 'react-router-dom'
import { createNode } from '@/api/nodes'
import { keys } from '@/api/keys'
import { Field, FormError } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import type { CreateNodeResponse } from '@/types/api'
import { EnrollmentPanel } from './EnrollmentPanel'

export function AddNodeDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>{open && <AddNodeForm onClose={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function AddNodeForm({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState('')
  const [multiplier, setMultiplier] = useState('1')
  const [created, setCreated] = useState<CreateNodeResponse | null>(null)
  const [showErrors, setShowErrors] = useState(false)

  const m = Number(multiplier)
  const nameError = name.trim().length === 0 || name.trim().length > 64 ? 'Имя: 1–64 символа' : null
  const multError = !(m > 0 && m <= 100) ? 'Множитель: число больше 0 и не больше 100' : null

  const create = useApiMutation(() => createNode(name.trim(), m), {
    invalidate: [keys.nodes],
    onSuccess: setCreated,
    silentError: true,
  })

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (nameError || multError) {
      setShowErrors(true)
      return
    }
    create.mutate(undefined)
  }

  if (created) {
    return (
      <>
        <DialogHeader>
          <DialogTitle>Нода «{created.node.name}» создана</DialogTitle>
          <DialogDescription>Выполните команду на сервере — агент сам получит сертификат и подключится к панели.</DialogDescription>
        </DialogHeader>
        <EnrollmentPanel enrollment={created.enrollment} />
        <DialogFooter>
          <Button variant="outline" asChild>
            <Link to={`/nodes/${created.node.id}`} onClick={onClose}>Открыть ноду</Link>
          </Button>
          <Button onClick={onClose}>Готово</Button>
        </DialogFooter>
      </>
    )
  }

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>Добавить ноду</DialogTitle>
        <DialogDescription>Панель создаст запись и выдаст одноразовую команду установки агента.</DialogDescription>
      </DialogHeader>
      <div className="grid gap-4">
        <Field label="Название" htmlFor="node-name" error={showErrors ? nameError : null}>
          <Input id="node-name" autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="de-1" />
        </Field>
        <Field label="Множитель трафика" htmlFor="node-mult" error={showErrors ? multError : null} hint="1 — как есть, 2 — трафик этой ноды считается вдвое">
          <Input id="node-mult" inputMode="decimal" value={multiplier} onChange={(e) => setMultiplier(e.target.value)} />
        </Field>
        <FormError message={create.error ? errorMessage(create.error) : null} />
      </div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>Отмена</Button>
        <Button type="submit" disabled={create.isPending}>{create.isPending ? 'Создание…' : 'Создать'}</Button>
      </DialogFooter>
    </form>
  )
}
