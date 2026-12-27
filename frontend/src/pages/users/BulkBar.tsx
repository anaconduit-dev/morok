import { useState } from 'react'
import { bulkUsers } from '@/api/users'
import { keys } from '@/api/keys'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { useToast } from '@/hooks/useToast'
import type { BulkAction } from '@/types/api'

interface Props {
  selected: string[]
  onClear: () => void
}

const ACTION_LABEL: Record<BulkAction, string> = {
  reset_traffic: 'трафик сброшен',
  enable: 'пользователи включены',
  disable: 'пользователи отключены',
  extend: 'срок продлён',
  delete: 'пользователи удалены',
  rotate_sub_token: 'ссылки заменены',
}

/** Sticky bar for actions on the selected users (one API call, per-user result). */
export function BulkBar({ selected, onClear }: Props) {
  const confirm = useConfirm()
  const toast = useToast()
  const [days, setDays] = useState('30')

  const run = useApiMutation((v: { action: BulkAction; days?: number }) => bulkUsers({ user_ids: selected, ...v }), {
    invalidate: [keys.usersAll, keys.groups, keys.overview],
    onSuccess: (res, v) => {
      if (res.failed.length === 0) toast.success(`Готово: ${ACTION_LABEL[v.action]} (${res.processed})`)
      else toast.error(`Обработано ${res.processed}, ошибок ${res.failed.length}: ${res.failed[0].error}`)
      onClear()
    },
  })

  const withConfirm = async (action: BulkAction, title: string, description: string, destructive = false) => {
    if (await confirm({ title, description, confirmLabel: 'Выполнить', destructive })) run.mutate({ action })
  }

  const n = selected.length
  const daysOk = /^\d+$/.test(days) && Number(days) >= 1 && Number(days) <= 3650

  return (
    <div className="sticky bottom-4 z-10 mt-4 flex flex-wrap items-center gap-2 rounded-xl border bg-card p-3 shadow-lg">
      <span className="mr-2 text-sm font-medium">Выбрано: {n}</span>
      <Button size="sm" variant="outline" disabled={run.isPending} onClick={() => run.mutate({ action: 'enable' })}>Включить</Button>
      <Button size="sm" variant="outline" disabled={run.isPending} onClick={() => run.mutate({ action: 'disable' })}>Отключить</Button>
      <Button
        size="sm"
        variant="outline"
        disabled={run.isPending}
        onClick={() => withConfirm('reset_traffic', 'Сбросить трафик?', `Счётчик использованного трафика обнулится у ${n} польз.`)}
      >
        Сбросить трафик
      </Button>
      <span className="flex items-center gap-1">
        <Input aria-label="Дней" className="h-8 w-16" inputMode="numeric" value={days} onChange={(e) => setDays(e.target.value)} />
        <Button size="sm" variant="outline" disabled={run.isPending || !daysOk} onClick={() => run.mutate({ action: 'extend', days: Number(days) })}>
          Продлить, дн.
        </Button>
      </span>
      <Button
        size="sm"
        variant="outline"
        disabled={run.isPending}
        onClick={() => withConfirm('rotate_sub_token', 'Заменить ссылки подписки?', `Старые ссылки ${n} польз. перестанут работать.`, true)}
      >
        Новые ссылки
      </Button>
      <Button
        size="sm"
        variant="destructive"
        disabled={run.isPending}
        onClick={() => withConfirm('delete', `Удалить пользователей: ${n}?`, 'Они немедленно пропадут со всех нод. Действие необратимо.', true)}
      >
        Удалить
      </Button>
      <Button size="sm" variant="ghost" className="ml-auto" onClick={onClear}>Снять выбор</Button>
    </div>
  )
}
