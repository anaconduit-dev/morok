import { useCallback } from 'react'
import { useToast } from './useToast'

/** Copies text; falls back to a hidden textarea where the async clipboard API is unavailable (http). */
export function useClipboard() {
  const toast = useToast()
  return useCallback(
    async (text: string, label = 'Скопировано') => {
      try {
        if (navigator.clipboard && window.isSecureContext) {
          await navigator.clipboard.writeText(text)
        } else {
          const ta = document.createElement('textarea')
          ta.value = text
          ta.style.position = 'fixed'
          ta.style.opacity = '0'
          document.body.appendChild(ta)
          ta.select()
          document.execCommand('copy')
          document.body.removeChild(ta)
        }
        toast.success(label)
      } catch {
        toast.error('Не удалось скопировать — выделите текст вручную')
      }
    },
    [toast],
  )
}
