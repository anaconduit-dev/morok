import { useState } from 'react'
import { Eye } from 'lucide-react'
import { preview } from '@/api/subscription'
import { CodeBlock } from '@/components/common/CopyButton'
import { Field } from '@/components/common/Field'
import { UserStatusBadge } from '@/components/common/StatusBadge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input, Select } from '@/components/ui/input'
import { useUsers } from '@/hooks/users'
import { useApiMutation } from '@/hooks/useApiMutation'
import { useDebounce } from '@/hooks/useDebounce'
import type { PanelUser } from '@/types/api'

const FORMATS: [string, string][] = [
  ['', 'Определить по User-Agent'],
  ['base64_uri', 'Base64 (ссылки)'],
  ['mihomo', 'Mihomo / Clash (YAML)'],
  ['singbox', 'sing-box (JSON)'],
  ['html', 'HTML-страница'],
]

/** Shows exactly what a user would be served, without hitting the public endpoint (no logs, no rate limit). */
export function PreviewTab() {
  const [search, setSearch] = useState('')
  const [user, setUser] = useState<PanelUser | null>(null)
  const [format, setFormat] = useState('')
  const [ua, setUa] = useState('')
  const debounced = useDebounce(search.trim(), 300)
  const found = useUsers({ search: debounced || undefined, limit: 6, offset: 0 })

  const run = useApiMutation(() => preview(user!.id, format || undefined, ua.trim() || undefined))
  const result = run.data

  return (
    <div className="grid gap-4 lg:grid-cols-[22rem_1fr]">
      <Card>
        <CardContent className="grid gap-4 p-5">
          <Field label="Пользователь" htmlFor="pv-search">
            <Input id="pv-search" placeholder="Начните вводить имя…" value={search} onChange={(e) => setSearch(e.target.value)} />
          </Field>
          <ul className="flex flex-col gap-1">
            {found.data?.items.map((u) => (
              <li key={u.id}>
                <button
                  type="button"
                  onClick={() => setUser(u)}
                  className={`flex w-full items-center justify-between gap-2 rounded-md border px-3 py-2 text-left text-sm hover:bg-muted ${user?.id === u.id ? 'border-primary bg-primary/5' : ''}`}
                >
                  <span className="truncate">{u.username}</span>
                  <UserStatusBadge status={u.status} />
                </button>
              </li>
            ))}
          </ul>
          <Field label="Формат" htmlFor="pv-format">
            <Select id="pv-format" value={format} onChange={(e) => setFormat(e.target.value)}>
              {FORMATS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </Select>
          </Field>
          <Field label="User-Agent (для правил)" htmlFor="pv-ua" hint="Если формат не выбран, он определяется по этой строке и правилам">
            <Input id="pv-ua" placeholder="Happ/1.5.0" value={ua} onChange={(e) => setUa(e.target.value)} />
          </Field>
          <Button disabled={!user || run.isPending} onClick={() => run.mutate(undefined)}>
            <Eye /> {run.isPending ? 'Загрузка…' : 'Показать'}
          </Button>
        </CardContent>
      </Card>

      <div className="min-w-0">
        {!result ? (
          <p className="rounded-xl border border-dashed py-16 text-center text-sm text-muted-foreground">
            Выберите пользователя и нажмите «Показать».
          </p>
        ) : (
          <div className="grid gap-4">
            <div className="text-sm text-muted-foreground">Content-Type: <code>{result.content_type}</code></div>
            {result.headers.length > 0 && (
              <Card>
                <CardContent className="p-4">
                  <h3 className="mb-2 text-sm font-semibold">Заголовки ответа</h3>
                  <dl className="grid gap-1 text-xs">
                    {result.headers.map(([k, v]) => (
                      <div key={k} className="grid grid-cols-[12rem_1fr] gap-2">
                        <dt className="font-mono text-muted-foreground">{k}</dt>
                        <dd className="break-all font-mono">{v}</dd>
                      </div>
                    ))}
                  </dl>
                </CardContent>
              </Card>
            )}
            <CodeBlock value={result.body || '(пустое тело)'} maxHeight="max-h-[32rem]" />
          </div>
        )}
      </div>
    </div>
  )
}
