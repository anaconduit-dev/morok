import { useState, type FormEvent } from 'react'
import { Dices, RefreshCw } from 'lucide-react'
import { genPassword, genUuid } from '@/api/inbounds'
import { keys } from '@/api/keys'
import { createUser, extendUser, rotateCredentials, rotateSubToken, updateUser } from '@/api/users'
import { CodeBlock } from '@/components/common/CopyButton'
import { Field, FormError } from '@/components/common/Field'
import { UserStatusBadge } from '@/components/common/StatusBadge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Checkbox, Input, Select, Switch, Textarea } from '@/components/ui/input'
import { useGroups } from '@/hooks/users'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { errorMessage } from '@/lib/errors'
import { USER_STATUS_LABEL } from '@/lib/labels'
import type { PanelUser } from '@/types/api'
import {
  emptyUserForm, formFromUser, toPatch, toSpec, validateUserForm, type ExpiryMode, type UserFormState,
} from './userForm'

interface Props {
  user?: PanelUser | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function UserDialog({ user, open, onOpenChange }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent wide>
        {open && <UserForm key={user?.id ?? 'new'} user={user ?? null} onClose={() => onOpenChange(false)} />}
      </DialogContent>
    </Dialog>
  )
}

const INVALIDATE = [keys.usersAll, keys.groups, keys.overview] as const

function UserForm({ user, onClose }: { user: PanelUser | null; onClose: () => void }) {
  const editing = user !== null
  const groups = useGroups()
  const confirm = useConfirm()
  const [f, setF] = useState<UserFormState>(() => (user ? formFromUser(user) : emptyUserForm()))
  const [showErrors, setShowErrors] = useState(false)
  const [created, setCreated] = useState<PanelUser | null>(null)
  const [extendDays, setExtendDays] = useState('30')
  const errors = validateUserForm(f, editing)
  const err = (k: string) => (showErrors ? errors[k] : undefined)
  const set = <K extends keyof UserFormState>(k: K, v: UserFormState[K]) => setF((p) => ({ ...p, [k]: v }))

  const save = useApiMutation(
    (state: UserFormState) => (user ? updateUser(user.id, toPatch(state, user)) : createUser(toSpec(state))),
    {
      invalidate: INVALIDATE,
      success: editing ? 'Пользователь сохранён' : undefined,
      onSuccess: (u) => (editing ? onClose() : setCreated(u)),
      silentError: true,
    },
  )
  const genId = useApiMutation(genUuid, { onSuccess: (r) => set('vlessUuid', r.uuid) })
  const genPw = useApiMutation(() => genPassword(18), { onSuccess: (r) => set('password', r.password) })
  const extend = useApiMutation((days: number) => extendUser(user!.id, days), {
    invalidate: INVALIDATE,
    success: (_u, d) => `Срок продлён на ${d} дн.`,
    onSuccess: onClose,
  })
  const rotateSub = useApiMutation(() => rotateSubToken(user!.id), {
    invalidate: INVALIDATE,
    success: 'Ссылка подписки заменена, старая больше не работает',
    onSuccess: onClose,
  })
  const rotateCred = useApiMutation(() => rotateCredentials(user!.id), {
    invalidate: INVALIDATE,
    success: 'Учётные данные заменены',
    onSuccess: onClose,
  })

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (Object.keys(errors).length > 0) {
      setShowErrors(true)
      return
    }
    save.mutate(f)
  }

  if (created) {
    return (
      <>
        <DialogHeader>
          <DialogTitle>Пользователь «{created.username}» создан</DialogTitle>
          <DialogDescription>Передайте ему ссылку подписки.</DialogDescription>
        </DialogHeader>
        <CodeBlock value={created.sub_url} maxHeight="max-h-24" />
        <DialogFooter><Button onClick={onClose}>Готово</Button></DialogFooter>
      </>
    )
  }

  const toggleGroup = (id: string, on: boolean) => set('groupIds', on ? [...f.groupIds, id] : f.groupIds.filter((g) => g !== id))

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>{editing ? `Пользователь «${user.username}»` : 'Новый пользователь'}</DialogTitle>
        {editing && (
          <DialogDescription className="flex items-center gap-2">
            <UserStatusBadge status={user.status} />
            {user.status === 'expired' && 'Продлите срок, чтобы вернуть доступ.'}
            {user.status === 'traffic_exceeded' && 'Увеличьте лимит или сбросьте трафик.'}
          </DialogDescription>
        )}
      </DialogHeader>

      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Имя" htmlFor="u-name" error={err('username')}>
          <Input id="u-name" autoFocus value={f.username} onChange={(e) => set('username', e.target.value)} />
        </Field>
        <Field label="Telegram ID" htmlFor="u-tg" error={err('telegramId')}>
          <Input id="u-tg" inputMode="numeric" value={f.telegramId} onChange={(e) => set('telegramId', e.target.value)} />
        </Field>
        <Field label="Лимит трафика, ГБ" htmlFor="u-limit" error={err('limitGb')} hint="Пусто или 0 — без лимита">
          <Input id="u-limit" inputMode="decimal" value={f.limitGb} onChange={(e) => set('limitGb', e.target.value)} />
        </Field>
        <Field label="Максимум устройств" htmlFor="u-dev" error={err('maxDevices')} hint="0 — без ограничения (сейчас превышение только фиксируется в журнале)">
          <Input id="u-dev" inputMode="numeric" value={f.maxDevices} onChange={(e) => set('maxDevices', e.target.value)} />
        </Field>
        <Field label="Срок действия" htmlFor="u-exp-mode">
          <Select id="u-exp-mode" value={f.expiryMode} onChange={(e) => set('expiryMode', e.target.value as ExpiryMode)}>
            <option value="never">Бессрочно</option>
            {!editing && <option value="days">Через N дней</option>}
            <option value="date">До даты</option>
          </Select>
        </Field>
        {f.expiryMode === 'days' && (
          <Field label="Дней" htmlFor="u-exp-days" error={err('expiryDays')}>
            <Input id="u-exp-days" inputMode="numeric" value={f.expiryDays} onChange={(e) => set('expiryDays', e.target.value)} />
          </Field>
        )}
        {f.expiryMode === 'date' && (
          <Field label="Дата и время (ваш часовой пояс)" htmlFor="u-exp-date" error={err('expiryDate')}>
            <Input id="u-exp-date" type="datetime-local" value={f.expiryDate} onChange={(e) => set('expiryDate', e.target.value)} />
          </Field>
        )}
        <Field label="Flow (VLESS, только TCP)" htmlFor="u-flow">
          <Select id="u-flow" value={f.flow} onChange={(e) => set('flow', e.target.value)}>
            <option value="xtls-rprx-vision">xtls-rprx-vision</option>
            <option value="">без flow</option>
          </Select>
        </Field>
        <Field label="Заметка" htmlFor="u-note">
          <Textarea id="u-note" rows={2} value={f.note} onChange={(e) => set('note', e.target.value)} />
        </Field>
      </div>

      <h3 className="mb-2 mt-6 text-sm font-semibold">Группы доступа</h3>
      {groups.data && groups.data.length === 0 && <p className="text-sm text-muted-foreground">Групп ещё нет — пользователь не получит серверов, пока вы не создадите группу.</p>}
      <div className="grid gap-2 sm:grid-cols-2">
        {groups.data?.map((g) => (
          <label key={g.id} className="flex items-center gap-2 rounded-md border px-3 py-2 text-sm">
            <Checkbox checked={f.groupIds.includes(g.id)} onChange={(e) => toggleGroup(g.id, e.target.checked)} />
            <span className="truncate">{g.name}</span>
          </label>
        ))}
      </div>

      {editing && (user.status === 'active' || user.status === 'disabled') && (
        <label className="mt-4 flex items-center justify-between gap-3 text-sm">
          Доступ включён <Switch checked={f.enabled} onCheckedChange={(v) => set('enabled', v)} aria-label="Доступ включён" />
        </label>
      )}
      {editing && (user.status === 'expired' || user.status === 'traffic_exceeded') && (
        <p className="mt-4 text-sm text-muted-foreground">Статус «{USER_STATUS_LABEL[user.status]}» снимается автоматически после исправления причины.</p>
      )}

      {!editing && (
        <details className="mt-6 rounded-md border px-3 py-2">
          <summary className="cursor-pointer text-sm font-medium">Дополнительно: учётные данные и токен</summary>
          <p className="mt-2 text-xs text-muted-foreground">Всё необязательно: пустые поля панель сгенерирует сама.</p>
          <div className="mt-3 grid gap-4 sm:grid-cols-2">
            <Field
              label="UUID (VLESS / VMess)"
              htmlFor="u-uuid"
              error={err('vlessUuid')}
              action={<Button variant="outline" size="sm" onClick={() => genId.mutate(undefined)}><Dices /> UUID</Button>}
            >
              <Input id="u-uuid" className="font-mono text-xs" value={f.vlessUuid} onChange={(e) => set('vlessUuid', e.target.value)} />
            </Field>
            <Field
              label="Пароль (Trojan / Shadowsocks)"
              htmlFor="u-pw"
              error={err('password')}
              action={<Button variant="outline" size="sm" onClick={() => genPw.mutate(undefined)}><Dices /> Пароль</Button>}
            >
              <Input id="u-pw" className="font-mono text-xs" value={f.password} onChange={(e) => set('password', e.target.value)} />
            </Field>
            <Field label="Токен подписки" htmlFor="u-token" error={err('subToken')} hint="16–64 символа [A-Za-z0-9_-]" className="sm:col-span-2">
              <Input id="u-token" className="font-mono text-xs" value={f.subToken} onChange={(e) => set('subToken', e.target.value)} />
            </Field>
          </div>
        </details>
      )}

      {editing && (
        <div className="mt-6 rounded-md border px-3 py-3">
          <h3 className="mb-3 text-sm font-semibold">Быстрые действия</h3>
          <div className="flex flex-wrap items-end gap-2">
            <div className="flex items-end gap-2">
              <Field label="Продлить на, дней" htmlFor="u-ext" className="w-32">
                <Input id="u-ext" inputMode="numeric" value={extendDays} onChange={(e) => setExtendDays(e.target.value)} />
              </Field>
              <Button
                variant="outline"
                disabled={extend.isPending || !/^\d+$/.test(extendDays) || Number(extendDays) < 1}
                onClick={() => extend.mutate(Number(extendDays))}
              >
                Продлить
              </Button>
            </div>
            <Button
              variant="outline"
              onClick={async () => {
                const ok = await confirm({ title: 'Заменить ссылку подписки?', description: 'Старая ссылка перестанет работать, пользователю нужно будет отправить новую.', confirmLabel: 'Заменить' })
                if (ok) rotateSub.mutate(undefined)
              }}
            >
              <RefreshCw /> Новая ссылка
            </Button>
            <Button
              variant="outline"
              onClick={async () => {
                const ok = await confirm({ title: 'Заменить UUID и пароль?', description: 'Клиентские конфиги с прежними данными перестанут работать до обновления подписки.', confirmLabel: 'Заменить', destructive: true })
                if (ok) rotateCred.mutate(undefined)
              }}
            >
              <RefreshCw /> Новые учётные данные
            </Button>
          </div>
        </div>
      )}

      <div className="mt-4"><FormError message={save.error ? errorMessage(save.error) : null} /></div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>Отмена</Button>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
      </DialogFooter>
    </form>
  )
}
