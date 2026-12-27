import { useState, type FormEvent } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { RefreshCw } from 'lucide-react'
import { keys } from '@/api/keys'
import { listXrayReleases, updateXrayBulk, updateXrayOnNode } from '@/api/nodes'
import { Field, FormError } from '@/components/common/Field'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Checkbox, Input, Select } from '@/components/ui/input'
import { useXrayReleases } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import { formatRelative } from '@/lib/format'
import { firstError, validateHttpsUrl, validateSha256, validateXrayVersion } from '@/lib/validators'
import type { PanelNode, XrayUpdateDelivery } from '@/types/api'
import { installedVersions, latestStable, releaseLabel, visibleReleases } from './xrayVersions'

interface Props {
  open: boolean
  onOpenChange: (o: boolean) => void
  /** Single node; when absent the update goes to every online node. */
  node?: PanelNode
  nodes?: PanelNode[]
}

export function XrayUpdateDialog({ open, onOpenChange, node, nodes }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>{open && <Form node={node} nodes={nodes ?? []} onClose={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function Form({ node, nodes, onClose }: { node?: PanelNode; nodes: PanelNode[]; onClose: () => void }) {
  const qc = useQueryClient()
  const releases = useXrayReleases(true)
  const [picked, setPicked] = useState('')
  const [includePre, setIncludePre] = useState(false)
  const [manual, setManual] = useState(false)
  const [version, setVersion] = useState('')
  const [url, setUrl] = useState('')
  const [sha, setSha] = useState('')
  const [showErrors, setShowErrors] = useState(false)
  const [result, setResult] = useState<XrayUpdateDelivery[] | null>(null)

  const scope = node ? [node] : nodes.filter((n) => n.online)
  const installed = installedVersions(scope.map((n) => n.runtime?.xray_version || n.xray_version))
  const catalogue = releases.data
  const visible = visibleReleases(catalogue?.releases ?? [], includePre)
  const latest = latestStable(catalogue?.releases ?? [])?.version ?? null
  // Until the admin picks something, offer the newest stable release.
  const selected = visible.some((r) => r.version === picked) ? picked : (latest ?? visible[0]?.version ?? '')
  const selectedRelease = visible.find((r) => r.version === selected)

  const refresh = useApiMutation(() => listXrayReleases(true), {
    onSuccess: (d) => qc.setQueryData(keys.xrayReleases, d),
    success: 'Список версий обновлён',
  })

  const effectiveVersion = manual ? version.trim() : selected
  const errors = {
    version: validateXrayVersion(effectiveVersion),
    url: manual ? validateHttpsUrl(url.trim(), 'Ссылка') : null,
    sha: manual ? validateSha256(sha.trim()) : null,
  }
  const invalid = firstError(errors.version, errors.url, errors.sha) !== null
  const nameOf = (id: string) => nodes.find((n) => n.id === id)?.name ?? node?.name ?? id.slice(0, 8)

  const run = useApiMutation(
    () => {
      const body = manual
        ? { version: effectiveVersion, download_url: url.trim(), sha256: sha.trim().toLowerCase() }
        : { version: effectiveVersion }
      return node ? updateXrayOnNode(node.id, body) : updateXrayBulk(body)
    },
    { invalidate: [keys.nodes], onSuccess: setResult, silentError: true },
  )

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (invalid) {
      setShowErrors(true)
      return
    }
    run.mutate(undefined)
  }

  if (result) {
    return (
      <>
        <DialogHeader>
          <DialogTitle>Команда отправлена</DialogTitle>
          <DialogDescription>
            Агенты скачивают файл, проверяют хэш и тестируют конфиг; при неудаче версия откатывается. Итог смотрите в журнале.
          </DialogDescription>
        </DialogHeader>
        {result.length === 0 ? (
          <p className="text-sm text-muted-foreground">Нет нод в сети — отправлять некому.</p>
        ) : (
          <ul className="flex flex-col gap-3 text-sm">
            {result.map((r) => (
              <li key={r.node_id} className="flex items-start justify-between gap-3">
                <span>
                  {nameOf(r.node_id)}
                  {r.asset && <span className="block text-xs text-muted-foreground">{r.asset}</span>}
                  {r.error && <span className="block text-xs text-destructive">{r.error}</span>}
                </span>
                {r.error ? (
                  <Badge variant="destructive">не отправлено</Badge>
                ) : (
                  <Badge variant={r.delivered ? 'success' : 'warning'}>{r.delivered ? 'доставлено' : 'нода не в сети'}</Badge>
                )}
              </li>
            ))}
          </ul>
        )}
        <DialogFooter><Button onClick={onClose}>Закрыть</Button></DialogFooter>
      </>
    )
  }

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>Обновить Xray{node ? ` на «${node.name}»` : ' на всех нодах в сети'}</DialogTitle>
        <DialogDescription>
          {installed.length > 0 ? `Сейчас установлено: ${installed.join(', ')}. ` : ''}
          Выберите версию — ссылку и контрольную сумму панель возьмёт из релиза на GitHub для архитектуры каждой ноды.
        </DialogDescription>
      </DialogHeader>

      <div className="grid gap-4">
        {!manual && (
          <>
            {releases.isLoading && <p className="text-sm text-muted-foreground">Загружаю список версий с GitHub…</p>}
            {releases.error && (
              <div role="alert" className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm">
                {errorMessage(releases.error)}
                <div className="mt-2">
                  <Button variant="outline" size="sm" onClick={() => setManual(true)}>Указать ссылку и SHA-256 вручную</Button>
                </div>
              </div>
            )}
            {catalogue && (
              <>
                <Field
                  label="Версия"
                  htmlFor="xv-pick"
                  error={showErrors ? errors.version : null}
                  action={
                    <Button variant="ghost" size="sm" disabled={refresh.isPending} onClick={() => refresh.mutate(undefined)}>
                      <RefreshCw className={refresh.isPending ? 'animate-spin' : ''} /> Обновить список
                    </Button>
                  }
                  hint={
                    selectedRelease?.notes_url ? (
                      <a className="text-primary underline" href={selectedRelease.notes_url} target="_blank" rel="noreferrer">
                        Что нового в {selectedRelease.version}
                      </a>
                    ) : undefined
                  }
                >
                  <Select id="xv-pick" value={selected} onChange={(e) => setPicked(e.target.value)}>
                    {visible.length === 0 && <option value="">нет доступных версий</option>}
                    {visible.map((r) => (
                      <option key={r.version} value={r.version}>{releaseLabel(r, latest, installed)}</option>
                    ))}
                  </Select>
                </Field>
                <label className="flex items-center gap-2 text-sm">
                  <Checkbox checked={includePre} onChange={(e) => setIncludePre(e.target.checked)} /> Показывать pre-release
                </label>
                {catalogue.stale && (
                  <p className="text-xs text-warning">
                    GitHub сейчас недоступен — показан сохранённый список ({formatRelative(catalogue.fetched_at)}).
                  </p>
                )}
              </>
            )}
          </>
        )}

        {manual && (
          <>
            <Field label="Версия" htmlFor="xv" error={showErrors ? errors.version : null}>
              <Input id="xv" placeholder="25.1.1" value={version} onChange={(e) => setVersion(e.target.value)} />
            </Field>
            <Field label="Ссылка на файл (https)" htmlFor="xu" error={showErrors ? errors.url : null}>
              <Input id="xu" placeholder="https://github.com/XTLS/Xray-core/releases/download/v25.1.1/Xray-linux-64.zip" value={url} onChange={(e) => setUrl(e.target.value)} />
            </Field>
            <Field label="SHA-256 файла" htmlFor="xs" error={showErrors ? errors.sha : null} hint="Хэш скачиваемого файла (zip), например из файла .dgst релиза">
              <Input id="xs" className="font-mono text-xs" value={sha} onChange={(e) => setSha(e.target.value)} />
            </Field>
          </>
        )}

        <button type="button" className="self-start text-xs text-primary underline" onClick={() => setManual((m) => !m)}>
          {manual ? 'Выбрать версию из списка GitHub' : 'Указать ссылку и SHA-256 вручную'}
        </button>

        <FormError message={run.error ? errorMessage(run.error) : null} />
      </div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>Отмена</Button>
        <Button type="submit" disabled={run.isPending || (!manual && !selected)}>
          {run.isPending ? 'Отправка…' : effectiveVersion ? `Обновить до ${effectiveVersion}` : 'Обновить'}
        </Button>
      </DialogFooter>
    </form>
  )
}
