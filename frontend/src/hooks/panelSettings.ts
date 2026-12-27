import { useQuery } from '@tanstack/react-query'
import { keys } from '@/api/keys'
import { getPanelSettings } from '@/api/settings'

export const usePanelSettings = () => useQuery({ queryKey: keys.panelSettings, queryFn: getPanelSettings })
