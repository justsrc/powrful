import type { PreferenceEvent, StatusBarItem, Theme } from '@/bindings'
import { defineStore } from 'pinia'
import { ref } from 'vue'
import { events } from '@/bindings'
import { DEFAULT_UPDATE_INTERVAL, sanitizePreferences } from '@/lib/preferences'

export const usePreference = defineStore('preference', () => {
  const theme = ref<Theme>('system')
  const animationsEnabled = ref(true)
  const updateInterval = ref(DEFAULT_UPDATE_INTERVAL)
  const language = ref('auto')
  const statusBarItem = ref<StatusBarItem>('system')
  const statusBarShowCharging = ref(true)
  const hideOnStartup = ref(false)

  return {
    theme,
    animationsEnabled,
    updateInterval,
    language,
    statusBarItem,
    statusBarShowCharging,
    hideOnStartup,
  }
}, {
  tauri: {
    saveOnChange: true,
    saveStrategy: 'debounce',
    saveInterval: 1000,
  },
})

const startPromises = new WeakMap<object, Promise<void>>()

/**
 * Start the Pinia Tauri store once per store instance so concurrent callers wait
 * for hydration, sanitization, and backend event sync before reading or watching state.
 */
export function startPreference(preference = usePreference()): Promise<void> {
  const existing = startPromises.get(preference)
  if (existing)
    return existing

  const pending = preference.$tauri.start()
    .then(async () => {
      const repaired = sanitizePreferences(preference)
      for (const [key, value] of Object.entries(repaired)) {
        await events.preferenceEvent.emit({ [key]: value } as unknown as PreferenceEvent).catch(() => {})
      }
    })
    .catch((error) => {
      startPromises.delete(preference)
      throw error
    })

  startPromises.set(preference, pending)
  return pending
}

export function usePreferenceAsync() {
  const preference = usePreference()
  const isLoading = ref(true)
  startPreference(preference)
    .catch(() => {})
    .finally(() => {
      isLoading.value = false
    })
  return { preference, isLoading }
}
