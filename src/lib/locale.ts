export const SUPPORTED_LOCALES = ['en', 'zh-CN', 'zh-TW'] as const

export type SupportedLocale = (typeof SUPPORTED_LOCALES)[number]

/**
 * Match a single BCP 47 or POSIX locale tag to a supported locale.
 */
export function matchSupportedLocale(preferred: string | undefined): SupportedLocale | undefined {
  if (!preferred)
    return undefined

  const baseTag = preferred.trim().split(/[.@]/, 1)[0]
  if (!baseTag)
    return undefined

  const [primary, ...subtags] = baseTag.toLowerCase().split(/[-_]+/).filter(Boolean)
  if (primary === 'en')
    return 'en'

  if (primary === 'zh') {
    if (subtags.includes('hans'))
      return 'zh-CN'
    if (subtags.includes('hant') || subtags.includes('tw') || subtags.includes('hk') || subtags.includes('mo'))
      return 'zh-TW'
    return 'zh-CN'
  }

  return undefined
}

/**
 * Resolve a browser or persisted locale tag to one of the supported locales.
 */
export function resolveLocale(preferred: string | undefined, fallback: SupportedLocale = 'en'): SupportedLocale {
  return matchSupportedLocale(preferred) ?? fallback
}

/**
 * Resolve an ordered list of preferred locale tags to the first supported locale.
 */
export function resolvePreferredLocale(preferred: readonly string[] | undefined, fallback: SupportedLocale = 'en'): SupportedLocale {
  if (!preferred?.length)
    return fallback

  for (const tag of preferred) {
    const matched = matchSupportedLocale(tag)
    if (matched)
      return matched
  }

  return fallback
}

/**
 * Resolve the active locale from a stored preference (including "auto") and browser languages.
 */
export function resolveActiveLocale(
  preferred: string | undefined,
  browserLanguages: readonly string[] | undefined,
  fallback: SupportedLocale = 'en',
): SupportedLocale {
  const browserLocale = resolvePreferredLocale(browserLanguages, fallback)
  const normalized = preferred?.trim().toLowerCase()
  if (!normalized || normalized === 'auto')
    return browserLocale

  return resolveLocale(preferred, browserLocale)
}
