import { useState, type FormEvent } from 'react'
import { Dices } from 'lucide-react'
import { createOutbound, genPassword, genUuid, updateOutbound } from '@/api/inbounds'
import { keys } from '@/api/keys'
import { Field, FormError } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input, Select, Switch, Textarea } from '@/components/ui/input'
import { useAllInbounds } from '@/hooks/inventory'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import { OUTBOUND_KIND_LABEL, PROTOCOL_LABEL, SS_METHODS } from '@/lib/labels'
import type { Outbound, OutboundKind } from '@/types/api'
import {
  emptyOutboundForm, formFromOutbound, toPatch, toSpec, validateOutboundForm, type OutboundFormState,
} from './outboundForm'

interface Props {
  nodeId: string
  outbound?: Outbound | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function OutboundDialog({ nodeId, outbound, open, onOpenChange }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        {open && <OutboundForm key={outbound?.id ?? 'new'} nodeId={nodeId} outbound={outbound ?? null} onDone={() => onOpenChange(false)} />}
      </DialogContent>
    </Dialog>
  )
}

function OutboundForm({ nodeId, outbound, onDone }: { nodeId: string; outbound: Outbound | null; onDone: () => void }) {
  const editing = outbound !== null
  const inbounds = useAllInbounds()
  const [f, setF] = useState<OutboundFormState>(() => (outbound ? formFromOutbound(outbound) : emptyOutboundForm()))
  const [showErrors, setShowErrors] = useState(false)
  const set = <K extends keyof OutboundFormState>(k: K, v: OutboundFormState[K]) => setF((p) => ({ ...p, [k]: v }))

  const target = inbounds.data.find((i) => i.id === f.targetInboundId) ?? null
  const targetProtocol = target?.protocol ?? null
  const errors = validateOutboundForm(f, targetProtocol)
  const err = (k: string) => (showErrors ? errors[k] : undefined)

  const save = useApiMutation(
    (state: OutboundFormState) =>
      outbound ? updateOutbound(outbound.id, toPatch(state, targetProtocol)) : createOutbound(nodeId, toSpec(state, targetProtocol)),
    {
      invalidate: [keys.outbounds(nodeId), keys.node(nodeId), keys.nodeConfig(nodeId)],
      success: editing ? 'Аутбаунд сохранён' : 'Аутбаунд создан',
      onSuccess: onDone,
      silentError: true,
    },
  )
  const genId = useApiMutation(genUuid, { onSuccess: (r) => set('credId', r.uuid) })
  const genPw = useApiMutation(() => genPassword(18), { onSuccess: (r) => set('credPassword', r.password) })

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (Object.keys(errors).length > 0) {
      setShowErrors(true)
      return
    }
    save.mutate(f)
  }

  const needsId = targetProtocol === 'vless' || targetProtocol === 'vmess'
  const needsPassword = targetProtocol === 'trojan' || targetProtocol === 'shadowsocks'

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>{editing ? `Аутбаунд «${outbound.tag}»` : 'Новый аутбаунд'}</DialogTitle>
        <DialogDescription>
          Каскад подключает эту ноду к инбаунду (обычно на другой ноде) как клиента. Циклы между нодами запрещены.
        </DialogDescription>
      </DialogHeader>

      <div className="grid gap-4">
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="Тег" htmlFor="ob-tag" error={err('tag')} hint="Не используйте direct, block, api, api-in">
            <Input id="ob-tag" value={f.tag} onChange={(e) => set('tag', e.target.value)} />
          </Field>
          <Field label="Тип" htmlFor="ob-kind" hint={editing ? 'Тип нельзя изменить' : undefined}>
            <Select id="ob-kind" value={f.kind} disabled={editing} onChange={(e) => set('kind', e.target.value as OutboundKind)}>
              {(Object.keys(OUTBOUND_KIND_LABEL) as OutboundKind[]).map((k) => <option key={k} value={k}>{OUTBOUND_KIND_LABEL[k]}</option>)}
            </Select>
          </Field>
        </div>

        {f.kind === 'cascade' && (
          <>
            <Field label="Целевой инбаунд" htmlFor="ob-target" error={err('targetInboundId')} hint="У инбаунда должен быть публичный хост">
              <Select id="ob-target" value={f.targetInboundId} onChange={(e) => set('targetInboundId', e.target.value)}>
                <option value="">— выберите —</option>
                {inbounds.data.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.nodeName} / {i.tag} ({PROTOCOL_LABEL[i.protocol]})
                  </option>
                ))}
              </Select>
            </Field>
            {needsId && (
              <Field
                label="ID клиента (UUID)"
                htmlFor="ob-id"
                error={err('credId')}
                hint="UUID пользователя, у которого есть доступ к целевому инбаунду"
                action={<Button variant="outline" size="sm" disabled={genId.isPending} onClick={() => genId.mutate(undefined)}><Dices /> Сгенерировать</Button>}
              >
                <Input id="ob-id" className="font-mono" value={f.credId} onChange={(e) => set('credId', e.target.value)} />
              </Field>
            )}
            {targetProtocol === 'vless' && (
              <Field label="Flow" htmlFor="ob-flow">
                <Select id="ob-flow" value={f.credFlow} onChange={(e) => set('credFlow', e.target.value)}>
                  <option value="xtls-rprx-vision">xtls-rprx-vision</option>
                  <option value="">— без flow —</option>
                </Select>
              </Field>
            )}
            {needsPassword && (
              <Field
                label="Пароль"
                htmlFor="ob-pw"
                error={err('credPassword')}
                action={<Button variant="outline" size="sm" disabled={genPw.isPending} onClick={() => genPw.mutate(undefined)}><Dices /> Сгенерировать</Button>}
              >
                <Input id="ob-pw" className="font-mono" value={f.credPassword} onChange={(e) => set('credPassword', e.target.value)} />
              </Field>
            )}
            {targetProtocol === 'shadowsocks' && (
              <Field label="Шифр" htmlFor="ob-method">
                <Select id="ob-method" value={f.credMethod} onChange={(e) => set('credMethod', e.target.value)}>
                  {SS_METHODS.map((m) => <option key={m} value={m}>{m}</option>)}
                </Select>
              </Field>
            )}
            {editing && (f.credId === '***' || f.credPassword === '***') && (
              <p className="text-xs text-muted-foreground">Сохранённые учётные данные скрыты (***): оставьте как есть, чтобы не менять.</p>
            )}
          </>
        )}

        {f.kind === 'proxy' && (
          <Field label="Outbound (JSON без поля tag)" htmlFor="ob-json" error={err('proxyJson')} hint="Нужно поле protocol, например socks / http / wireguard">
            <Textarea id="ob-json" rows={8} className="font-mono text-xs" value={f.proxyJson} onChange={(e) => set('proxyJson', e.target.value)} />
          </Field>
        )}

        <label className="flex items-center justify-between gap-3 text-sm">
          Включён <Switch checked={f.enabled} onCheckedChange={(v) => set('enabled', v)} aria-label="Включён" />
        </label>
      </div>

      <div className="mt-4"><FormError message={save.error ? errorMessage(save.error) : null} /></div>
      <DialogFooter>
        <Button variant="outline" onClick={onDone}>Отмена</Button>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
      </DialogFooter>
    </form>
  )
}
