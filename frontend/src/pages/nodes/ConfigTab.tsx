import { Send } from 'lucide-react'
import { keys } from '@/api/keys'
import { publishNode } from '@/api/nodes'
import { ApiError } from '@/api/client'
import { CodeBlock } from '@/components/common/CopyButton'
import { BlockSkeleton, EmptyState, ErrorState } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { useNodeConfig } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'

export function ConfigTab({ nodeId }: { nodeId: string }) {
  const config = useNodeConfig(nodeId, true)
  const publish = useApiMutation((force: boolean) => publishNode(nodeId, force), {
    invalidate: [keys.nodeConfig(nodeId), keys.node(nodeId)],
    success: (r) => (r.changed ? `Опубликована ревизия ${r.revision}` : r.pushed ? 'Конфигурация отправлена повторно' : 'Изменений нет'),
  })

  if (config.isLoading) return <BlockSkeleton className="h-64" />
  if (config.error instanceof ApiError && config.error.status === 404) {
    return (
      <EmptyState
        title="Конфигурация ещё не опубликована"
        description="Она создаётся при первом изменении инбаундов или подключении ноды."
        action={<Button disabled={publish.isPending} onClick={() => publish.mutate(false)}><Send /> Опубликовать</Button>}
      />
    )
  }
  if (config.error) return <ErrorState error={config.error} onRetry={() => void config.refetch()} />
  const c = config.data
  if (!c) return null

  const applied = c.applied_revision === c.revision
  return (
    <>
      <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2 text-sm">
          <span>Ревизия <b>{c.revision}</b></span>
          <Badge variant={applied ? 'success' : 'warning'}>{applied ? 'применена на ноде' : `на ноде: ${c.applied_revision}`}</Badge>
          <code className="text-xs text-muted-foreground" title="SHA-256">{c.sha256.slice(0, 16)}…</code>
        </div>
        <Button variant="outline" disabled={publish.isPending} onClick={() => publish.mutate(true)}>
          <Send /> Отправить на ноду повторно
        </Button>
      </div>
      <p className="mb-2 text-xs text-muted-foreground">
        Только для чтения. Массив <code>clients</code> всегда пуст: пользователи добавляются на лету без перезапуска Xray.
      </p>
      <CodeBlock value={JSON.stringify(c.config, null, 2)} maxHeight="max-h-[32rem]" />
    </>
  )
}
