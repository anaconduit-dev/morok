import { useState } from 'react'
import { keys } from '@/api/keys'
import { updateSettings } from '@/api/subscription'
import { KeyValueEditor, pairsFromRecord, recordFromPairs } from '@/components/common/KeyValueEditor'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { useApiMutation } from '@/hooks/useApiMutation'
import type { SubscriptionSettings } from '@/types/api'

const RESERVED = ['content-type', 'content-length', 'content-encoding', 'transfer-encoding', 'connection', 'host', 'set-cookie', 'subscription-userinfo']

export function HeadersTab({ settings }: { settings: SubscriptionSettings }) {
  const [pairs, setPairs] = useState(() => pairsFromRecord(settings.custom_headers))
  const reserved = pairs.filter((p) => RESERVED.includes(p.key.trim().toLowerCase()))
  const invalidName = pairs.some((p) => p.key.trim() !== '' && !/^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/.test(p.key.trim()))
  const save = useApiMutation(() => updateSettings({ custom_headers: recordFromPairs(pairs) }), {
    invalidate: [keys.settings],
    success: 'Заголовки сохранены',
  })

  return (
    <Card>
      <CardContent className="p-5">
        <p className="mb-4 max-w-2xl text-sm text-muted-foreground">
          Дополнительные HTTP-заголовки, которые получают <b>все</b> клиенты подписки (например <code>Support-Url</code>,{' '}
          <code>Profile-Web-Page-Url</code>, <code>Routing-Url</code>). Заголовки отдельных правил User-Agent переопределяют эти. Служебные заголовки
          (<code>Content-Type</code>, <code>Content-Length</code>, <code>Set-Cookie</code>, <code>Subscription-Userinfo</code> и др.) менять нельзя.
        </p>
        <KeyValueEditor value={pairs} onChange={setPairs} />
        {reserved.length > 0 && <p className="mt-3 text-sm text-destructive">Зарезервировано: {reserved.map((p) => p.key).join(', ')}</p>}
        {invalidName && <p className="mt-3 text-sm text-destructive">Недопустимое имя заголовка.</p>}
        <div className="mt-4">
          <Button disabled={save.isPending || reserved.length > 0 || invalidName} onClick={() => save.mutate(undefined)}>Сохранить</Button>
        </div>
      </CardContent>
    </Card>
  )
}
