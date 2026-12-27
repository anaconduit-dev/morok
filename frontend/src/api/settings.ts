import { get, patch } from './client'
import type { PanelSettings, PanelSettingsPatch } from '@/types/api'

export const getPanelSettings = () => get<PanelSettings>('/settings')
export const updatePanelSettings = (body: PanelSettingsPatch) => patch<PanelSettings>('/settings', body)
