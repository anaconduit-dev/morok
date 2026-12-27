import { useState, type FormEvent, type ReactNode } from 'react'
import { useNavigate } from 'react-router-dom'
import { keys } from '@/api/keys'
import { deleteNode, revokeNode, updateNode } from '@/api/nodes'
import { Field } from '@/components/common/Field'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { daysUntil, formatDateTime, formatRelative } from '@/lib/format'
import { validatePort } from '@/lib/validators'
import type { PanelNode } from '@/types/api'

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-4 py-2 text-sm">
      <span className="text-muted-foreground">{label}</span>
      <span className="break-all text-right">{children}</span>
    </div>
  )
}

export function NodeSettingsTab({ node }: { node: PanelNode }) {
  const navigate = useNavigate()
  const confirm = useConfirm()
  const [name, setName] = useState(node.name)
  const [multiplier, setMultiplier] = useState(String(node.traffic_multiplier))
  const [apiPort, setApiPort] = useState(String(node.api_port))
  const [showErrors, setShowErrors] = useState(false)

  const m = Number(multiplier)
  const errors = {
    name: name.trim().length === 0 || name.trim().length > 64 ? 'Имя: 1–64 символа' : null,
    multiplier: !(m > 0 && m <= 100) ? 'Множитель: больше 0 и не больше 100' : null,
    apiPort: validatePort(apiPort, 'API-порт'),
  }
  const invalid = Object.values(errors).some(Boolean)

  const save = useApiMutation(
    () => updateNode(node.id, { name: name.trim(), traffic_multiplier: m, api_port: Number(apiPort) }),
    { invalidate: [keys.node(node.id), keys.nodes, keys.nodeConfig(node.id)], success: 'Настройки ноды сохранены' },
  )
  const revoke = useApiMutation(() => revokeNode(node.id), {
    invalidate: [keys.node(node.id), keys.nodes],
    success: 'Сертификат отозван, соединение закрыто',
  })
  const remove = useApiMutation(() => deleteNode(node.id), {
    invalidate: [keys.nodes],
    success: 'Нода удалена',
    onSuccess: () => navigate('/nodes'),
  })

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (invalid) {
      setShowErrors(true)
      return
    }
    save.mutate(undefined)
  }

  const certDays = daysUntil(node.cert_not_after)

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Card>
        <CardHeader><CardTitle>Параметры</CardTitle></CardHeader>
        <CardContent>
          <form onSubmit={submit} noValidate className="grid gap-4">
            <Field label="Название" htmlFor="ns-name" error={showErrors ? errors.name : null}>
              <Input id="ns-name" value={name} onChange={(e) => setName(e.target.value)} />
            </Field>
            <Field label="Множитель трафика" htmlFor="ns-mult" error={showErrors ? errors.multiplier : null} hint="Применяется к новому трафику">
              <Input id="ns-mult" inputMode="decimal" value={multiplier} onChange={(e) => setMultiplier(e.target.value)} />
            </Field>
            <Field label="Локальный API-порт Xray" htmlFor="ns-api" error={showErrors ? errors.apiPort : null} hint="Порт в конфиге по умолчанию. Агент подставляет свой XRAY_API_ADDR, поэтому совпадать с ним не обязательно">
              <Input id="ns-api" inputMode="numeric" value={apiPort} onChange={(e) => setApiPort(e.target.value)} />
            </Field>
            <div><Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button></div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Состояние</CardTitle></CardHeader>
        <CardContent className="divide-y">
          <Row label="Хост">{node.hostname ?? '—'}{node.os ? ` · ${node.os}/${node.arch ?? '?'}` : ''}</Row>
          <Row label="Агент / Xray">{node.agent_version ?? '—'} / {node.runtime?.xray_version || node.xray_version || '—'}</Row>
          <Row label="Последний контакт">{node.online ? 'на связи' : formatRelative(node.last_seen_at)}</Row>
          <Row label="Конфиг (опубликован / применён)">{node.config_version} / {node.applied_config_version}</Row>
          <Row label="Серийный номер сертификата"><code className="text-xs">{node.cert_serial ?? '—'}</code></Row>
          <Row label="Сертификат действителен до">
            {formatDateTime(node.cert_not_after)}{' '}
            {certDays !== null && certDays < 30 && <Badge variant={certDays < 0 ? 'destructive' : 'warning'}>{certDays < 0 ? 'истёк' : `осталось ${certDays} дн.`}</Badge>}
          </Row>
          {certDays !== null && certDays < 30 && (
            <p className="pt-3 text-xs text-muted-foreground">
              Перевыпуск: нажмите «Новый токен» вверху страницы и выполните на ноде <code>xray-node-agent enroll --force …</code>.
            </p>
          )}
        </CardContent>
      </Card>

      <Card className="border-destructive/40 lg:col-span-2">
        <CardHeader><CardTitle className="text-destructive">Опасная зона</CardTitle></CardHeader>
        <CardContent className="flex flex-wrap gap-3">
          <Button
            variant="outline"
            disabled={node.is_cert_revoked || revoke.isPending}
            onClick={async () => {
              const ok = await confirm({
                title: `Отозвать сертификат ноды «${node.name}»?`,
                description: 'Агент немедленно потеряет связь с панелью и не сможет подключиться, пока вы не выдадите новый токен и не выполните enroll --force.',
                confirmLabel: 'Отозвать',
                destructive: true,
              })
              if (ok) revoke.mutate(undefined)
            }}
          >
            {node.is_cert_revoked ? 'Сертификат отозван' : 'Отозвать сертификат'}
          </Button>
          <Button
            variant="destructive"
            disabled={remove.isPending}
            onClick={async () => {
              const ok = await confirm({
                title: `Удалить ноду «${node.name}»?`,
                description: 'Будут удалены её инбаунды и аутбаунды; пользователи потеряют доступ к этим серверам. Если на инбаунды ноды ссылаются каскады других нод, удаление будет отклонено.',
                confirmLabel: 'Удалить',
                destructive: true,
              })
              if (ok) remove.mutate(undefined)
            }}
          >
            Удалить ноду
          </Button>
        </CardContent>
      </Card>
    </div>
  )
}
