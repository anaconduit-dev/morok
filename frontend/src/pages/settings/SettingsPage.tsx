import { useState, type FormEvent } from 'react'
import { Trash2 } from 'lucide-react'
import { keys } from '@/api/keys'
import { updatePanelSettings } from '@/api/settings'
import { CopyButton } from '@/components/common/CopyButton'
import { Field } from '@/components/common/Field'
import { PageHeader } from '@/components/common/PageHeader'
import { BlockSkeleton, ErrorState } from '@/components/common/States'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { usePanelSettings } from '@/hooks/panelSettings'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import { normalizeSubPath, validateSubPath } from '@/lib/validators'
import type { PanelSettings } from '@/types/api'

export function SettingsPage() {
  const settings = usePanelSettings()
  return (
    <>
      <PageHeader title="Настройки" description="Параметры панели, которые хранятся в базе данных и применяются сразу, без перезапуска." />
      {settings.isLoading ? (
        <BlockSkeleton className="h-64" />
      ) : settings.error ? (
        <ErrorState error={settings.error} onRetry={() => void settings.refetch()} />
      ) : settings.data ? (
        // `key` re-initialises the form when the saved value changes.
        <SubscriptionLinks key={`${settings.data.sub_path}|${settings.data.sub_legacy_paths.join(',')}`} settings={settings.data} />
      ) : null}
    </>
  )
}

function SubscriptionLinks({ settings }: { settings: PanelSettings }) {
  const confirm = useConfirm()
  const [draft, setDraft] = useState(settings.sub_path)
  const [showErrors, setShowErrors] = useState(false)

  const normalized = normalizeSubPath(draft)
  const error = validateSubPath(draft)
  const changed = normalized !== settings.sub_path
  const base = settings.sub_base_url

  const save = useApiMutation((path: string) => updatePanelSettings({ sub_path: path }), {
    invalidate: [keys.panelSettings, keys.usersAll],
    success: 'Путь сохранён: новые ссылки уже работают',
  })
  const removeLegacy = useApiMutation(
    (path: string) => updatePanelSettings({ sub_legacy_paths: settings.sub_legacy_paths.filter((p) => p !== path) }),
    { invalidate: [keys.panelSettings], success: 'Прежний путь удалён' },
  )

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (error) {
      setShowErrors(true)
      return
    }
    const ok = await confirm({
      title: 'Сменить путь ссылок подписки?',
      description: (
        <>
          Новые ссылки будут выглядеть так: <code>{base}/{normalized}/…</code>. Прежний путь <code>/{settings.sub_path}/</code> продолжит работать,
          пока вы не удалите его ниже, поэтому уже розданные ссылки не сломаются. Если перед панелью стоит nginx с отдельными правилами для
          путей, добавьте в него новый путь.
        </>
      ),
      confirmLabel: 'Сменить путь',
    })
    if (ok) save.mutate(normalized)
  }

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Card>
        <CardHeader><CardTitle>Ссылки подписок</CardTitle></CardHeader>
        <CardContent>
          <form onSubmit={(e) => void submit(e)} noValidate className="grid gap-4">
            <Field label="Базовый адрес" hint="Берётся из переменной SUB_BASE_URL в .env панели; здесь только для просмотра">
              <Input value={base} readOnly className="font-mono text-xs" />
            </Field>
            <Field
              label="Путь"
              htmlFor="sub-path"
              error={showErrors ? error : null}
              hint="От 1 до 5 частей из A–Z a–z 0–9 _ - через «/», например s или vpn/sub. Длинный нестандартный путь заодно прячет панель от сканеров"
            >
              <Input id="sub-path" className="font-mono" value={draft} onChange={(e) => setDraft(e.target.value)} aria-invalid={!!(showErrors && error)} />
            </Field>
            <div className="rounded-md border bg-muted/50 px-3 py-2 text-xs">
              <span className="text-muted-foreground">Ссылка будет такой: </span>
              <code className="break-all">{base}/{error ? '…' : normalized}/&lt;токен&gt;</code>
            </div>
            <div>
              <Button type="submit" disabled={!changed || save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Прежние пути</CardTitle></CardHeader>
        <CardContent>
          <p className="mb-3 text-sm text-muted-foreground">
            После смены пути старый остаётся рабочим, чтобы розданные ссылки не перестали обновляться в приложениях. Когда пользователи перейдут на новые
            ссылки, удалите прежний путь — запросы по нему начнут получать 404.
          </p>
          <ul className="flex flex-col gap-2">
            <li className="flex items-center justify-between gap-2 rounded-md border px-3 py-2 text-sm">
              <code className="break-all">{base}/{settings.sub_path}/…</code>
              <Badge variant="success">текущий</Badge>
            </li>
            {settings.sub_legacy_paths.map((p) => (
              <li key={p} className="flex items-center justify-between gap-2 rounded-md border px-3 py-2 text-sm">
                <code className="break-all">{base}/{p}/…</code>
                <span className="flex items-center gap-1">
                  <CopyButton value={`${base}/${p}/`} title="Копировать префикс" label="Префикс скопирован" />
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={`Удалить путь ${p}`}
                    disabled={removeLegacy.isPending}
                    onClick={async () => {
                      const ok = await confirm({
                        title: `Удалить прежний путь «${p}»?`,
                        description: `Ссылки вида ${base}/${p}/… перестанут работать (ответ 404). Убедитесь, что пользователи уже используют новые ссылки.`,
                        confirmLabel: 'Удалить',
                        destructive: true,
                      })
                      if (ok) removeLegacy.mutate(p)
                    }}
                  >
                    <Trash2 />
                  </Button>
                </span>
              </li>
            ))}
            {settings.sub_legacy_paths.length === 0 && <li className="text-sm text-muted-foreground">Других путей нет.</li>}
          </ul>
        </CardContent>
      </Card>
    </div>
  )
}
