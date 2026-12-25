import { commands, events } from '@/bindings'
import { resolveLocale, type SupportedLocale } from '@/lib/locale'
import { useI18n } from 'vue-i18n'

export function useSetup() {
  const i18n = useI18n()
  const preferedLang = usePreferredLanguages()
  const preference = usePreference()
  const preferDark = usePreferredDark()

  i18n.locale.value = resolveLocale(preferedLang.value[0], 'en')

  const applyTheme = async (theme = preference.theme) => {
    document.documentElement.classList.toggle(
      'dark',
      theme === 'system' ? preferDark.value : theme === 'dark',
    )
    try {
      await commands.switchTheme(theme)
    }
    catch (err) {
      console.warn('[theme] switchTheme failed', err)
    }
  }

  preference.$tauri.start().then(() => {
    applyTheme()
    i18n.locale.value = resolveLocale(preference.language, i18n.locale.value as SupportedLocale)
  })

  watch([preferDark, () => preference.theme], () => applyTheme())

  events.preferenceEvent.listen(({ payload }) => {
    if ('theme' in payload) {
      applyTheme(payload.theme)
    }
    if ('language' in payload) {
      i18n.locale.value = resolveLocale(payload.language, i18n.locale.value as SupportedLocale)
    }
  })

  // notify rust to get a instant update
  onMounted(() => {
    events.windowLoadedEvent.emit()
  })
}
