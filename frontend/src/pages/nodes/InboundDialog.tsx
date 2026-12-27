import { useState, type FormEvent } from 'react'
import { KeyRound, Plus } from 'lucide-react'
import { createInbound, genRealityKeys, genShortId, updateInbound } from '@/api/inbounds'
import { keys } from '@/api/keys'
import { Field, FormError } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Checkbox, Input, Select, Switch } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import { FINGERPRINTS, PROTOCOL_LABEL, SECURITY_LABEL, SS_METHODS, TRANSPORT_LABEL } from '@/lib/labels'
import type { Inbound, Protocol, SecurityKind, TransportKind } from '@/types/api'
import {
  emptyInboundForm, formFromInbound, KEEP_KEY, toPatch, toSpec, validateInboundForm, type InboundFormState,
} from './inboundForm'

interface Props {
  nodeId: string
  inbound?: Inbound | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function InboundDialog({ nodeId, inbound, open, onOpenChange }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent wide>
        {open && <InboundForm key={inbound?.id ?? 'new'} nodeId={nodeId} inbound={inbound ?? null} onDone={() => onOpenChange(false)} />}
      </DialogContent>
    </Dialog>
  )
}

function InboundForm({ nodeId, inbound, onDone }: { nodeId: string; inbound: Inbound | null; onDone: () => void }) {
  const editing = inbound !== null
  const [f, setF] = useState<InboundFormState>(() => (inbound ? formFromInbound(inbound) : emptyInboundForm()))
  const [showErrors, setShowErrors] = useState(false)
  const errors = validateInboundForm(f)
  const err = (k: string) => (showErrors ? errors[k] : undefined)
  const set = <K extends keyof InboundFormState>(k: K, v: InboundFormState[K]) => setF((p) => ({ ...p, [k]: v }))

  const save = useApiMutation(
    (state: InboundFormState) => (inbound ? updateInbound(inbound.id, toPatch(state)) : createInbound(nodeId, toSpec(state))),
    {
      invalidate: [keys.inbounds(nodeId), keys.node(nodeId), keys.nodeConfig(nodeId), keys.groups],
      success: editing ? 'Инбаунд сохранён, конфигурация отправлена на ноду' : 'Инбаунд создан, конфигурация отправлена на ноду',
      onSuccess: onDone,
      silentError: true,
    },
  )
  const genKeys = useApiMutation(genRealityKeys, {
    onSuccess: (k) =>
      setF((p) => ({
        ...p,
        realityPrivateKey: k.private_key,
        realityPublicKey: k.public_key,
        realityShortIds: p.realityShortIds.trim() ? p.realityShortIds : k.short_id,
      })),
  })
  const genSid = useApiMutation(() => genShortId(8), {
    onSuccess: (r) => setF((p) => ({ ...p, realityShortIds: p.realityShortIds.trim() ? `${p.realityShortIds}, ${r.short_id}` : r.short_id })),
  })

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (Object.keys(errors).length > 0) {
      setShowErrors(true)
      return
    }
    save.mutate(f)
  }

  const t = f.transportKind
  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>{editing ? `Инбаунд «${inbound.tag}»` : 'Новый инбаунд'}</DialogTitle>
        <DialogDescription>
          Изменение проверяется на целостность конфигурации ноды до сохранения. Пользователи добавляются отдельно — через группы доступа.
        </DialogDescription>
      </DialogHeader>

      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Тег" htmlFor="ib-tag" error={err('tag')} hint="Уникален в пределах ноды">
          <Input id="ib-tag" value={f.tag} onChange={(e) => set('tag', e.target.value)} aria-invalid={!!err('tag')} />
        </Field>
        <Field label="Протокол" htmlFor="ib-proto" hint={editing ? 'Протокол нельзя изменить — создайте новый инбаунд' : undefined}>
          <Select id="ib-proto" value={f.protocol} disabled={editing} onChange={(e) => set('protocol', e.target.value as Protocol)}>
            {(Object.keys(PROTOCOL_LABEL) as Protocol[]).map((p) => <option key={p} value={p}>{PROTOCOL_LABEL[p]}</option>)}
          </Select>
        </Field>
        <Field label="Адрес прослушивания" htmlFor="ib-addr" error={err('listenAddr')}>
          <Input id="ib-addr" className="font-mono" value={f.listenAddr} onChange={(e) => set('listenAddr', e.target.value)} />
        </Field>
        <Field label="Порт" htmlFor="ib-port" error={err('listenPort')}>
          <Input id="ib-port" inputMode="numeric" value={f.listenPort} onChange={(e) => set('listenPort', e.target.value)} />
        </Field>
        <Field label="Публичный хост" htmlFor="ib-phost" error={err('publicHost')} hint="Адрес для клиентов и каскадов (домен или IP). Без него сервер не попадёт в подписки">
          <Input id="ib-phost" value={f.publicHost} onChange={(e) => set('publicHost', e.target.value)} />
        </Field>
        <Field label="Публичный порт" htmlFor="ib-pport" error={err('publicPort')} hint="Если отличается от порта прослушивания (проброс, CDN)">
          <Input id="ib-pport" inputMode="numeric" value={f.publicPort} onChange={(e) => set('publicPort', e.target.value)} />
        </Field>
      </div>

      <h3 className="mb-3 mt-6 text-sm font-semibold">Транспорт</h3>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Тип" htmlFor="ib-transport">
          <Select id="ib-transport" value={t} onChange={(e) => set('transportKind', e.target.value as TransportKind)}>
            {(Object.keys(TRANSPORT_LABEL) as TransportKind[]).map((k) => <option key={k} value={k}>{TRANSPORT_LABEL[k]}</option>)}
          </Select>
        </Field>
        {(t === 'ws' || t === 'httpupgrade' || t === 'xhttp') && (
          <>
            <Field label="Путь" htmlFor="ib-path">
              <Input id="ib-path" className="font-mono" value={f.path} onChange={(e) => set('path', e.target.value)} />
            </Field>
            <Field label="Host (заголовок)" htmlFor="ib-host">
              <Input id="ib-host" value={f.host} onChange={(e) => set('host', e.target.value)} />
            </Field>
          </>
        )}
        {t === 'xhttp' && (
          <Field label="Режим XHTTP" htmlFor="ib-xmode" hint="auto, packet-up, stream-up, stream-one; пусто = по умолчанию">
            <Input id="ib-xmode" value={f.xhttpMode} onChange={(e) => set('xhttpMode', e.target.value)} />
          </Field>
        )}
        {t === 'grpc' && (
          <>
            <Field label="Имя сервиса" htmlFor="ib-svc" error={err('serviceName')}>
              <Input id="ib-svc" value={f.serviceName} onChange={(e) => set('serviceName', e.target.value)} />
            </Field>
            <label className="flex items-center gap-2 self-end pb-2 text-sm">
              <Checkbox checked={f.multiMode} onChange={(e) => set('multiMode', e.target.checked)} /> Multi mode
            </label>
          </>
        )}
      </div>

      <h3 className="mb-3 mt-6 text-sm font-semibold">Шифрование</h3>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Тип" htmlFor="ib-sec" error={err('securityKind')}>
          <Select id="ib-sec" value={f.securityKind} onChange={(e) => set('securityKind', e.target.value as SecurityKind)}>
            {(Object.keys(SECURITY_LABEL) as SecurityKind[]).map((k) => <option key={k} value={k}>{SECURITY_LABEL[k]}</option>)}
          </Select>
        </Field>
        {f.securityKind !== 'none' && (
          <Field label="Отпечаток TLS (uTLS)" htmlFor="ib-fp">
            <Select id="ib-fp" value={f.fingerprint} onChange={(e) => set('fingerprint', e.target.value)}>
              {FINGERPRINTS.map((x) => <option key={x} value={x}>{x}</option>)}
            </Select>
          </Field>
        )}
      </div>

      {f.securityKind === 'tls' && (
        <div className="mt-4 grid gap-4 sm:grid-cols-2">
          <Field label="Server name" htmlFor="ib-sni" error={err('tlsServerName')}>
            <Input id="ib-sni" value={f.tlsServerName} onChange={(e) => set('tlsServerName', e.target.value)} />
          </Field>
          <Field label="ALPN" htmlFor="ib-alpn" hint="Через запятую: h2, http/1.1">
            <Input id="ib-alpn" value={f.tlsAlpn} onChange={(e) => set('tlsAlpn', e.target.value)} />
          </Field>
          <Field label="Файл сертификата на ноде" htmlFor="ib-cert" error={err('tlsCert')}>
            <Input id="ib-cert" className="font-mono" value={f.tlsCert} onChange={(e) => set('tlsCert', e.target.value)} />
          </Field>
          <Field label="Файл ключа на ноде" htmlFor="ib-key" error={err('tlsKey')}>
            <Input id="ib-key" className="font-mono" value={f.tlsKey} onChange={(e) => set('tlsKey', e.target.value)} />
          </Field>
        </div>
      )}

      {f.securityKind === 'reality' && (
        <div className="mt-4 grid gap-4 sm:grid-cols-2">
          <Field label="Dest" htmlFor="ib-dest" error={err('realityDest')} hint="Сайт-прикрытие, например www.example.com:443">
            <Input id="ib-dest" value={f.realityDest} onChange={(e) => set('realityDest', e.target.value)} />
          </Field>
          <Field label="Server names" htmlFor="ib-sn" error={err('realityServerNames')} hint="Через запятую">
            <Input id="ib-sn" value={f.realityServerNames} onChange={(e) => set('realityServerNames', e.target.value)} />
          </Field>
          <Field
            label="Приватный ключ x25519"
            htmlFor="ib-pk"
            className="sm:col-span-2"
            hint={
              editing && f.realityPrivateKey === KEEP_KEY
                ? 'Сохранённый ключ скрыт и останется прежним. «Сгенерировать» заменит его — клиентам понадобится новый публичный ключ'
                : 'Пусто — панель создаст ключ сама'
            }
            action={
              <Button variant="outline" size="sm" disabled={genKeys.isPending} onClick={() => genKeys.mutate(undefined)}>
                <KeyRound /> Сгенерировать пару
              </Button>
            }
          >
            <Input id="ib-pk" className="font-mono" value={f.realityPrivateKey} onChange={(e) => set('realityPrivateKey', e.target.value)} />
          </Field>
          {f.realityPublicKey && (
            <Field label="Публичный ключ (для клиентов)" htmlFor="ib-pub" className="sm:col-span-2">
              <Input id="ib-pub" className="font-mono" readOnly value={f.realityPublicKey} />
            </Field>
          )}
          <Field
            label="Short IDs"
            htmlFor="ib-sid"
            error={err('realityShortIds')}
            hint="Через запятую, 2–16 hex-символов. Пусто — будет создан один"
            action={
              <Button variant="outline" size="sm" disabled={genSid.isPending} onClick={() => genSid.mutate(undefined)}>
                <Plus /> shortId
              </Button>
            }
          >
            <Input id="ib-sid" className="font-mono" value={f.realityShortIds} onChange={(e) => set('realityShortIds', e.target.value)} />
          </Field>
          <Field label="SpiderX" htmlFor="ib-spx" hint="Необязательно, например /">
            <Input id="ib-spx" value={f.spiderX} onChange={(e) => set('spiderX', e.target.value)} />
          </Field>
        </div>
      )}

      {f.protocol === 'shadowsocks' && (
        <div className="mt-6 grid gap-4 sm:grid-cols-2">
          <Field label="Шифр Shadowsocks" htmlFor="ib-ss">
            <Select id="ib-ss" value={f.ssMethod} onChange={(e) => set('ssMethod', e.target.value)}>
              {SS_METHODS.map((m) => <option key={m} value={m}>{m}</option>)}
            </Select>
          </Field>
        </div>
      )}

      <div className="mt-6 grid gap-4 sm:grid-cols-2">
        <Field label="Комментарий" htmlFor="ib-remark" hint="Показывается в названии сервера в подписке">
          <Input id="ib-remark" value={f.remark} onChange={(e) => set('remark', e.target.value)} />
        </Field>
        <div className="flex flex-col justify-end gap-3 pb-1">
          <label className="flex items-center justify-between gap-3 text-sm">
            Sniffing <Switch checked={f.sniffing} onCheckedChange={(v) => set('sniffing', v)} aria-label="Sniffing" />
          </label>
          <label className="flex items-center justify-between gap-3 text-sm">
            Включён <Switch checked={f.enabled} onCheckedChange={(v) => set('enabled', v)} aria-label="Включён" />
          </label>
        </div>
      </div>

      <div className="mt-4">
        <FormError message={save.error ? errorMessage(save.error) : null} />
      </div>
      <DialogFooter>
        <Button variant="outline" onClick={onDone}>Отмена</Button>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
      </DialogFooter>
    </form>
  )
}
