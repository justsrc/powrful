import { describe, expect, it } from 'vitest'
import { resolveLocale } from '../locale'

describe('resolveLocale', () => {
  it('returns exact supported locales unchanged', () => {
    expect(resolveLocale('en')).toBe('en')
    expect(resolveLocale('zh-CN')).toBe('zh-CN')
    expect(resolveLocale('zh-TW')).toBe('zh-TW')
  })

  it('maps Traditional Chinese variants to zh-TW and Simplified variants to zh-CN', () => {
    expect(resolveLocale('zh-Hant-TW')).toBe('zh-TW')
    expect(resolveLocale('zh-HK')).toBe('zh-TW')
    expect(resolveLocale('zh-Hans-CN')).toBe('zh-CN')
    expect(resolveLocale('zh')).toBe('zh-CN')
  })

  it('maps regional English variants and falls back for unsupported locales', () => {
    expect(resolveLocale('en-US')).toBe('en')
    expect(resolveLocale('en-GB', 'zh-TW')).toBe('en')
    expect(resolveLocale('fr-FR', 'zh-CN')).toBe('zh-CN')
    expect(resolveLocale(undefined, 'en')).toBe('en')
  })
})
