import type { Theme } from '@/bindings'
import { usePreferredDark, usePreferredLanguages } from '@vueuse/core'
import { onMounted, onScopeDispose, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { commands, events } from '@/bindings'
import { resolveActiveLocale, resolvePreferredLocale } from '@/lib/locale'
import { startPreference, usePreference } from '@/stores/preference'

function getSystemDark(fallback: boolean) {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-color-scheme: dark)').matches
    : fallback
}

export function useSetup() {
  const i18n = useI18n()
  const preferedLang = usePreferredLanguages()
  const preference = usePreference()
  const preferDark = usePreferredDark()

  const activeTheme = ref<Theme>(preference.theme)
  const activeLanguage = ref<string>(preference.language)
  let lastSyncedTheme: Theme | undefined
  let themeSyncSeq = 0

  const syncLocale = (language = activeLanguage.value) => {
    const browserLocale = resolvePreferredLocale(preferedLang.value, 'en')
    i18n.locale.value = resolveActiveLocale(language, preferedLang.value, browserLocale)
  }

  const syncDarkClass = (theme: Theme) => {
    const isDark = theme === 'system'
      ? getSystemDark(preferDark.value)
      : theme === 'dark'
    document.documentElement.classList.toggle('dark', isDark)
  }

  const applyTheme = async (theme: Theme) => {
    const seq = ++themeSyncSeq

    if (theme !== 'system')
      syncDarkClass(theme)

    if (lastSyncedTheme !== theme) {
      lastSyncedTheme = theme
      try {
        await commands.switchTheme(theme)
      }
      catch (err) {
        if (lastSyncedTheme === theme)
          lastSyncedTheme = undefined
        console.warn('[theme] switchTheme failed', err)
      }
    }

    if (seq !== themeSyncSeq)
      return

    syncDarkClass(theme)
  }

  syncLocale()

  startPreference(preference).then(() => {
    activeTheme.value = preference.theme
    activeLanguage.value = preference.language
    syncLocale(activeLanguage.value)
    applyTheme(activeTheme.value)
  }).catch(() => {})

  watch(activeTheme, (theme) => {
    applyTheme(theme)
  })

  watch(() => preference.theme, (theme) => {
    activeTheme.value = theme
  })

  watch(preferDark, () => {
    if (activeTheme.value === 'system')
      syncDarkClass('system')
  })

  watch(() => preference.language, (language) => {
    activeLanguage.value = language
    syncLocale(language)
  })

  watch(preferedLang, () => {
    syncLocale(activeLanguage.value)
  })

  const unlistenPreference = events.preferenceEvent.listen(({ payload }) => {
    if (payload.theme !== undefined) {
      activeTheme.value = payload.theme
    }
    if (payload.language !== undefined) {
      activeLanguage.value = payload.language
      syncLocale(payload.language)
    }
  })

  onScopeDispose(() => {
    unlistenPreference.then(unlisten => unlisten()).catch(() => {})
  })

  // notify rust to get a instant update
  onMounted(() => {
    events.windowLoadedEvent.emit()
  })
}
