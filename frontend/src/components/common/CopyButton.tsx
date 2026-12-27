import { Copy } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useClipboard } from '@/hooks/useClipboard'

export function CopyButton({ value, label = 'Скопировано', title = 'Копировать', size = 'icon' }: { value: string; label?: string; title?: string; size?: 'icon' | 'sm' }) {
  const copy = useClipboard()
  return (
    <Button variant="ghost" size={size} title={title} aria-label={title} onClick={() => void copy(value, label)}>
      <Copy />
    </Button>
  )
}

/** Monospace block with a copy button (commands, tokens, JSON). */
export function CodeBlock({ value, maxHeight = 'max-h-96' }: { value: string; maxHeight?: string }) {
  return (
    <div className="relative rounded-md border bg-muted/50">
      <div className="absolute right-1 top-1">
        <CopyButton value={value} />
      </div>
      <pre className={`${maxHeight} overflow-auto p-3 pr-12 text-xs leading-relaxed whitespace-pre-wrap break-all`}>{value}</pre>
    </div>
  )
}
