import { useState } from 'react'
import { Link, useParams } from 'react-router-dom'
import { ArrowLeft, Download, KeyRound, RotateCw, Send } from 'lucide-react'
import { keys } from '@/api/keys'
import { newEnrollmentToken, publishNode, restartXray } from '@/api/nodes'
import { ApiError } from '@/api/client'
import { PageHeader } from '@/components/common/PageHeader'
import { BlockSkeleton, EmptyState, ErrorState } from '@/components/common/States'
import { NodeStatusBadge } from '@/components/common/StatusBadge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { useNode } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { useToast } from '@/hooks/useToast'
import type { Enrollment } from '@/types/api'
import { ConfigTab } from './ConfigTab'
import { EnrollmentPanel } from './EnrollmentPanel'
import { InboundsTab } from './InboundsTab'
import { NodeSettingsTab } from './NodeSettingsTab'
import { OutboundsTab } from './OutboundsTab'
import { RoutingTab } from './RoutingTab'
import { XrayUpdateDialog } from './XrayUpdateDialog'

export function NodeDetailPage() {
  const { id = '' } = useParams()
  const node = useNode(id)
  const confirm = useConfirm()
  const toast = useToast()
  const [xrayOpen, setXrayOpen] = useState(false)
  const [enrollment, setEnrollment] = useState<Enrollment | null>(null)

  const publish = useApiMutation(() => publishNode(id, true), {
    invalidate: [keys.node(id), keys.nodeConfig(id)],
    success: (r) => (r.pushed ? `Конфигурация (ревизия ${r.revision}) отправлена на ноду` : `Ревизия ${r.revision} сохранена; нода не в сети — получит при подключении`),
  })
  const restart = useApiMutation(() => restartXray(id), {
    invalidate: [keys.node(id)],
    onSuccess: (r) =>
      r.delivered
        ? toast.success('Команда отправлена. Результат — в статусе ноды и в журнале действий')
        : toast.error('Нода не в сети — команда не отправлена'),
  })
  const token = useApiMutation(() => newEnrollmentToken(id), { onSuccess: (r) => setEnrollment(r.enrollment) })

  if (node.isLoading) return <BlockSkeleton className="h-64" />
  if (node.error instanceof ApiError && node.error.status === 404) {
    return (
      <EmptyState
        title="Нода не найдена"
        action={<Button asChild variant="outline"><Link to="/nodes">К списку нод</Link></Button>}
      />
    )
  }
  if (node.error) return <ErrorState error={node.error} onRetry={() => void node.refetch()} />
  const n = node.data
  if (!n) return null

  return (
    <>
      <Link to="/nodes" className="mb-3 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">
        <ArrowLeft className="size-4" /> Все ноды
      </Link>
      <PageHeader
        title={n.name}
        description={
          <span className="inline-flex flex-wrap items-center gap-2">
            <NodeStatusBadge status={n.status} />
            {n.hostname && <span>{n.hostname}</span>}
            {n.runtime && <span>Xray {n.runtime.xray_version || '—'}</span>}
          </span>
        }
        actions={
          <>
            <Button variant="outline" disabled={publish.isPending} onClick={() => publish.mutate(undefined)}><Send /> Опубликовать</Button>
            <Button variant="outline" onClick={() => setXrayOpen(true)}><Download /> Обновить Xray</Button>
            <Button
              variant="outline"
              disabled={restart.isPending}
              onClick={async () => {
                const ok = await confirm({
                  title: `Перезапустить Xray на «${n.name}»?`,
                  description: 'Процесс будет запущен заново с текущей версией и конфигом; активные соединения кратко прервутся, пользователи вернутся автоматически.',
                  confirmLabel: 'Перезапустить',
                })
                if (ok) restart.mutate(undefined)
              }}
            >
              <RotateCw /> Перезапустить Xray
            </Button>
            <Button
              variant="outline"
              disabled={token.isPending}
              onClick={async () => {
                const ok = await confirm({
                  title: 'Выдать новый токен регистрации?',
                  description: 'Прежние неиспользованные токены этой ноды перестанут работать. Токен нужен для первой установки или перевыпуска сертификата.',
                  confirmLabel: 'Выдать токен',
                })
                if (ok) token.mutate(undefined)
              }}
            >
              <KeyRound /> Новый токен
            </Button>
          </>
        }
      />

      {n.last_config_error && (
        <div role="alert" className="mb-4 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm">
          <b>Нода отклонила конфигурацию:</b> {n.last_config_error}
        </div>
      )}

      <Tabs defaultValue="inbounds">
        <TabsList>
          <TabsTrigger value="inbounds">Инбаунды</TabsTrigger>
          <TabsTrigger value="outbounds">Аутбаунды и каскады</TabsTrigger>
          <TabsTrigger value="routing">Маршрутизация</TabsTrigger>
          <TabsTrigger value="config">Конфиг</TabsTrigger>
          <TabsTrigger value="settings">Настройки</TabsTrigger>
        </TabsList>
        <TabsContent value="inbounds"><InboundsTab nodeId={id} /></TabsContent>
        <TabsContent value="outbounds"><OutboundsTab nodeId={id} /></TabsContent>
        <TabsContent value="routing"><RoutingTab node={n} /></TabsContent>
        <TabsContent value="config"><ConfigTab nodeId={id} /></TabsContent>
        <TabsContent value="settings"><NodeSettingsTab node={n} /></TabsContent>
      </Tabs>

      <XrayUpdateDialog open={xrayOpen} onOpenChange={setXrayOpen} node={n} nodes={[n]} />

      <Dialog open={enrollment !== null} onOpenChange={(o) => !o && setEnrollment(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Новый токен для «{n.name}»</DialogTitle>
            <DialogDescription>Для переустановки агента или перевыпуска сертификата (<code>enroll --force</code>).</DialogDescription>
          </DialogHeader>
          {enrollment && <EnrollmentPanel enrollment={enrollment} />}
          <DialogFooter><Button onClick={() => setEnrollment(null)}>Готово</Button></DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
