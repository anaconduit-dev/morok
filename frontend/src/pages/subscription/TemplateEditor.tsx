import { useState } from 'react'
import { CheckCircle2 } from 'lucide-react'
import { ApiError } from '@/api/client'
import { validateTemplate } from '@/api/subscription'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/input'
import { validateJson } from '@/lib/validators'

interface Props {
  format: 'mihomo' | 'singbox'
  value: string
  onChange: (value: string) => void
  rows?: number
}

/** Monospace editor with a server-side syntax check (the same validation that runs on save). */
export function TemplateEditor({ format, value, onChange, rows = 16 }: Props) {
  const [status, setStatus] = useState<{ ok: boolean; message: string } | null>(null)
  const [checking, setChecking] = useState(false)

  const check = async () => {
    setChecking(true)
    try {
      if (format === 'singbox') {
        const local = validateJson(value)
        if (local) {
          setStatus({ ok: false, message: local })
          return
        }
      }
      await validateTemplate(format, value)
      setStatus({ ok: true, message: 'Синтаксис корректен' })
    } catch (e) {
      setStatus({ ok: false, message: e instanceof ApiError ? e.message : 'Не удалось проверить шаблон' })
    } finally {
      setChecking(false)
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <Textarea
        rows={rows}
        spellCheck={false}
        className="font-mono text-xs leading-relaxed"
        value={value}
        onChange={(e) => {
          onChange(e.target.value)
          setStatus(null)
        }}
      />
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="outline" size="sm" disabled={checking || !value.trim()} onClick={() => void check()}>
          <CheckCircle2 /> {checking ? 'Проверка…' : 'Проверить синтаксис'}
        </Button>
        {status && (
          <span role="status" className={`text-sm ${status.ok ? 'text-success' : 'text-destructive'}`}>{status.message}</span>
        )}
      </div>
    </div>
  )
}
