import type { StatusBarItem, Theme } from '@/bindings'
import { DEFAULT_UPDATE_INTERVAL, sanitizePreferences } from '@/lib/preferences'
import { defineStore } from 'pinia'
import { ref } from 'vue'

export const usePreference = defineStore('preference', () => {
  const theme = ref<Theme>('system')
  const animationsEnabled = ref(true)
  const updateInterval = ref(DEFAULT_UPDATE_INTERVAL)
  const language = ref('auto')
  const statusBarItem = ref<StatusBarItem>('system')
  const statusBarShowCharging = ref(true)

  return {
    theme,
    animationsEnabled,
    updateInterval,
    language,
    statusBarItem,
    statusBarShowCharging,
  }
}, {
  tauri: {
    saveOnChange: true,
    saveStrategy: 'debounce',
    saveInterval: 1000,
  },
})

export function usePreferenceAsync() {
  const preference = usePreference()
  const isLoading = ref(true)
  preference.$tauri.start().then(() => {
    sanitizePreferences(preference)
    isLoading.value = false
  })
  return { preference, isLoading }
}
