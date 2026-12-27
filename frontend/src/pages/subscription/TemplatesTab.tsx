import { useState } from 'react'
import { keys } from '@/api/keys'
import { updateSettings } from '@/api/subscription'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useConfirm } from '@/hooks/useConfirm'
import type { SubscriptionSettings } from '@/types/api'
import { TemplateEditor } from './TemplateEditor'

function TemplateCard({ format, title, custom, defaultText, hint }: { format: 'mihomo' | 'singbox'; title: string; custom: string | null; defaultText: string; hint: string }) {
  const confirm = useConfirm()
  const [text, setText] = useState(custom ?? defaultText)

  const save = useApiMutation(
    (value: string | null) => updateSettings(format === 'mihomo' ? { mihomo_template: value } : { singbox_template: value }),
    { invalidate: [keys.settings], success: 'Шаблон сохранён' },
  )

  const isDefault = text.trim() === defaultText.trim()
  const dirty = (custom ?? defaultText).trim() !== text.trim()

  return (
    <Card>
      <CardHeader className="flex-row items-center justify-between">
        <CardTitle className="text-base text-foreground">{title}</CardTitle>
        <Badge variant={custom === null ? 'secondary' : 'default'}>{custom === null ? 'по умолчанию' : 'свой шаблон'}</Badge>
      </CardHeader>
      <CardContent>
        <p className="mb-3 text-xs text-muted-foreground">{hint}</p>
        <TemplateEditor format={format} value={text} onChange={setText} />
        <div className="mt-3 flex flex-wrap gap-2">
          <Button disabled={!dirty || save.isPending} onClick={() => save.mutate(isDefault ? null : text)}>Сохранить</Button>
          <Button variant="outline" onClick={() => setText(defaultText)} disabled={isDefault}>Подставить стандартный</Button>
          <Button
            variant="ghost"
            disabled={custom === null || save.isPending}
            onClick={async () => {
              const ok = await confirm({ title: 'Сбросить шаблон?', description: 'Будет использоваться встроенный шаблон.', confirmLabel: 'Сбросить', destructive: true })
              if (ok) {
                save.mutate(null)
                setText(defaultText)
              }
            }}
          >
            Сбросить на сервере
          </Button>
        </div>
      </CardContent>
    </Card>
  )
}

export function TemplatesTab({ settings }: { settings: SubscriptionSettings }) {
  return (
    <div className="grid gap-6">
      <TemplateCard
        format="mihomo"
        title="Mihomo / Clash / FlClash (YAML)"
        custom={settings.mihomo_template}
        defaultText={settings.defaults.mihomo_template}
        hint="Строка, состоящая только из {{PROXIES}}, заменяется описаниями серверов, а {{PROXY_NAMES}} — списком их имён (отступ берётся из строки). Правила маршрутизации — обычный YAML-раздел rules."
      />
      <TemplateCard
        format="singbox"
        title="sing-box / SFA / SFI / Hiddify (JSON)"
        custom={settings.singbox_template}
        defaultText={settings.defaults.singbox_template}
        hint={'Внутри массива outbounds строка "{{PROXIES}}" заменяется серверами, а "{{PROXY_TAGS}}" внутри outbounds селектора / urltest — их тегами. Правила маршрутизации — раздел route.'}
      />
    </div>
  )
}
