import { describe, expect, it } from 'vitest'
import { matchSupportedLocale, resolveActiveLocale, resolveLocale, resolvePreferredLocale } from '../locale'

describe('resolveLocale', () => {
  it('returns exact supported locales unchanged', () => {
    expect(resolveLocale('en')).toBe('en')
    expect(resolveLocale('zh-CN')).toBe('zh-CN')
    expect(resolveLocale('zh-TW')).toBe('zh-TW')
  })

  it('maps Traditional Chinese variants to zh-TW and Simplified variants to zh-CN', () => {
    expect(resolveLocale('zh-Hant-TW')).toBe('zh-TW')
    expect(resolveLocale('zh-HK')).toBe('zh-TW')
    expect(resolveLocale('zh-MO')).toBe('zh-TW')
    expect(resolveLocale('zh-Hans-CN')).toBe('zh-CN')
    expect(resolveLocale('zh-Hans-TW')).toBe('zh-CN')
    expect(resolveLocale('zh')).toBe('zh-CN')
  })

  it('normalizes underscore and POSIX locale tags without misclassifying Traditional Chinese', () => {
    expect(resolveLocale('zh_TW')).toBe('zh-TW')
    expect(resolveLocale('zh_HK')).toBe('zh-TW')
    expect(resolveLocale('zh_MO')).toBe('zh-TW')
    expect(resolveLocale('zh_Hant_TW')).toBe('zh-TW')
    expect(resolveLocale('zh_TW.UTF-8')).toBe('zh-TW')
    expect(resolveLocale('zh_CN')).toBe('zh-CN')
    expect(resolveLocale('en_US')).toBe('en')
    expect(resolveLocale('en_GB.UTF-8')).toBe('en')
  })

  it('maps regional English variants and enforces subtag boundaries on fallback', () => {
    expect(resolveLocale('en-US')).toBe('en')
    expect(resolveLocale('en-GB', 'zh-TW')).toBe('en')
    expect(resolveLocale('fr-FR', 'zh-CN')).toBe('zh-CN')
    expect(resolveLocale('enigma', 'zh-TW')).toBe('zh-TW')
    expect(resolveLocale('zho', 'en')).toBe('en')
    expect(resolveLocale('   ', 'zh-TW')).toBe('zh-TW')
    expect(resolveLocale(undefined, 'en')).toBe('en')
    expect(matchSupportedLocale('fr-FR')).toBeUndefined()
  })
})

describe('resolvePreferredLocale', () => {
  it('picks the first supported tag from an ordered browser language list', () => {
    expect(resolvePreferredLocale(['fr-FR', 'zh-Hant-TW', 'en-US'])).toBe('zh-TW')
    expect(resolvePreferredLocale(['ja-JP', 'en-GB'])).toBe('en')
    expect(resolvePreferredLocale(['fr-FR', 'de-DE'], 'zh-CN')).toBe('zh-CN')
    expect(resolvePreferredLocale([])).toBe('en')
  })
})

describe('resolveActiveLocale', () => {
  it('uses browser languages when preference is auto or unset, and honors explicit tags', () => {
    expect(resolveActiveLocale('auto', ['zh-Hant-TW', 'en-US'])).toBe('zh-TW')
    expect(resolveActiveLocale(undefined, ['zh-CN'])).toBe('zh-CN')
    expect(resolveActiveLocale('en', ['zh-Hant-TW'])).toBe('en')
    expect(resolveActiveLocale('zh_TW', ['en-US'])).toBe('zh-TW')
    expect(resolveActiveLocale('fr-FR', ['zh-Hant-TW'])).toBe('zh-TW')
  })
})
