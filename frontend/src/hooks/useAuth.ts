import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import * as authApi from '@/api/auth'
import { keys } from '@/api/keys'
import { BASE_PATH } from '@/lib/basePath'

export function useMe() {
  return useQuery({ queryKey: keys.me, queryFn: authApi.me, retry: false, staleTime: 5 * 60_000 })
}

export function useLogin() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (v: { username: string; password: string }) => authApi.login(v.username, v.password),
    onSuccess: (me) => qc.setQueryData(keys.me, me),
  })
}

export function useLogout() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: authApi.logout,
    onSettled: () => {
      qc.clear()
      window.location.assign(`${BASE_PATH}/login`)
    },
  })
}
