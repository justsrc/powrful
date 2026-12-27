export const SUPPORTED_LOCALES = ['en', 'zh-CN', 'zh-TW'] as const

export type SupportedLocale = (typeof SUPPORTED_LOCALES)[number]

/**
 * Resolve a browser or persisted locale tag to one of the supported locales.
 */
export function resolveLocale(preferred: string | undefined, fallback: SupportedLocale = 'en'): SupportedLocale {
  if (!preferred)
    return fallback

  const normalized = preferred.trim()
  if ((SUPPORTED_LOCALES as readonly string[]).includes(normalized))
    return normalized as SupportedLocale

  const lower = normalized.toLowerCase()
  if (lower.startsWith('zh-tw') || lower.startsWith('zh-hk') || lower.startsWith('zh-mo') || lower.startsWith('zh-hant'))
    return 'zh-TW'
  if (lower.startsWith('zh'))
    return 'zh-CN'
  if (lower.startsWith('en'))
    return 'en'

  return fallback
}
