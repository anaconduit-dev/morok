import { useMutation, useQueryClient } from '@tanstack/react-query'
import { errorMessage } from '@/lib/errors'
import { useToast } from './useToast'

interface Options<V, D> {
  /** Query keys to invalidate after success. */
  invalidate?: readonly (readonly unknown[])[]
  success?: string | ((data: D, vars: V) => string)
  onSuccess?: (data: D, vars: V) => void
  /** Skip the error toast (the caller shows the error itself, e.g. inside a dialog). */
  silentError?: boolean
}

/** useMutation + toast on success/error + cache invalidation. */
export function useApiMutation<V, D>(fn: (vars: V) => Promise<D>, opts: Options<V, D> = {}) {
  const qc = useQueryClient()
  const toast = useToast()
  return useMutation<D, unknown, V>({
    mutationFn: fn,
    onSuccess: (data, vars) => {
      for (const key of opts.invalidate ?? []) void qc.invalidateQueries({ queryKey: key })
      const message = typeof opts.success === 'function' ? opts.success(data, vars) : opts.success
      if (message) toast.success(message)
      opts.onSuccess?.(data, vars)
    },
    onError: (e) => {
      if (!opts.silentError) toast.error(errorMessage(e))
    },
  })
}
