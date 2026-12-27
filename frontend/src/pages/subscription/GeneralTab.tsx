import { useState, type FormEvent } from 'react'
import { keys } from '@/api/keys'
import { updateSettings } from '@/api/subscription'
import { Field } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { validateHttpUrl } from '@/lib/validators'
import type { SubscriptionSettings } from '@/types/api'

const APPS: [string, string, string][] = [
  ['happ', 'Happ', 'https://www.happ.su/'],
  ['hiddify', 'Hiddify', 'https://hiddify.com/'],
  ['v2rayng', 'v2rayNG', 'https://github.com/2dust/v2rayNG/releases'],
]

export function GeneralTab({ settings }: { settings: SubscriptionSettings }) {
  const [brand, setBrand] = useState(settings.brand_name)
  const [support, setSupport] = useState(settings.support_url ?? '')
  const [interval, setIntervalH] = useState(String(settings.profile_update_interval_h))
  const [links, setLinks] = useState<Record<string, string>>(() => ({ ...settings.app_links }))
  const [showErrors, setShowErrors] = useState(false)

  const hours = Number(interval)
  const errors: Record<string, string | null> = {
    brand: brand.trim().length === 0 || brand.length > 64 ? 'Название: 1–64 символа' : null,
    support: support.trim() ? validateHttpUrl(support.trim(), 'Ссылка поддержки') : null,
    interval: !Number.isInteger(hours) || hours < 1 || hours > 168 ? 'Интервал: целое число часов 1–168' : null,
  }
  for (const [key, label] of APPS) {
    errors[key] = links[key]?.trim() ? validateHttpUrl(links[key].trim(), `Ссылка ${label}`) : null
  }
  const invalid = Object.values(errors).some(Boolean)

  const save = useApiMutation(
    () => {
      const app_links: Record<string, string> = {}
      for (const [key] of APPS) if (links[key]?.trim()) app_links[key] = links[key].trim()
      return updateSettings({
        brand_name: brand.trim(),
        support_url: support.trim() || null,
        profile_update_interval_h: hours,
        app_links,
      })
    },
    { invalidate: [keys.settings], success: 'Настройки подписок сохранены' },
  )

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (invalid) {
      setShowErrors(true)
      return
    }
    save.mutate(undefined)
  }

  return (
    <Card>
      <CardContent className="p-5">
        <form onSubmit={submit} noValidate className="grid max-w-2xl gap-4">
          <Field label="Название бренда" htmlFor="sb-brand" error={showErrors ? errors.brand : null} hint="Показывается на странице подписки и в клиентах (заголовок Profile-Title)">
            <Input id="sb-brand" value={brand} onChange={(e) => setBrand(e.target.value)} />
          </Field>
          <Field label="Ссылка на поддержку" htmlFor="sb-support" error={showErrors ? errors.support : null} hint="Добавляется в сообщения для неактивных пользователей">
            <Input id="sb-support" placeholder="https://t.me/my_support" value={support} onChange={(e) => setSupport(e.target.value)} />
          </Field>
          <Field label="Интервал обновления подписки, часов" htmlFor="sb-int" error={showErrors ? errors.interval : null} hint="Заголовок Profile-Update-Interval">
            <Input id="sb-int" inputMode="numeric" className="max-w-32" value={interval} onChange={(e) => setIntervalH(e.target.value)} />
          </Field>
          <div>
            <h3 className="mb-1 text-sm font-semibold">Страницы загрузки приложений</h3>
            <p className="mb-3 text-xs text-muted-foreground">Кнопка «Скачать» на странице подписки. Кнопки установки в один клик работают и без этих ссылок.</p>
            <div className="grid gap-3">
              {APPS.map(([key, label, placeholder]) => (
                <Field key={key} label={label} htmlFor={`sb-${key}`} error={showErrors ? errors[key] : null}>
                  <Input id={`sb-${key}`} placeholder={placeholder} value={links[key] ?? ''} onChange={(e) => setLinks((l) => ({ ...l, [key]: e.target.value }))} />
                </Field>
              ))}
            </div>
          </div>
          <div><Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button></div>
        </form>
      </CardContent>
    </Card>
  )
}
