import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { keys } from '@/api/keys'
import * as usersApi from '@/api/users'
import * as groupsApi from '@/api/groups'
import type { UserQuery } from '@/types/api'

export const useUsers = (q: UserQuery) =>
  useQuery({ queryKey: keys.users(q), queryFn: () => usersApi.listUsers(q), placeholderData: keepPreviousData })

export const useGroups = () => useQuery({ queryKey: keys.groups, queryFn: groupsApi.listGroups })
