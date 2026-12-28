/// <reference types="node" />

import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'
import { parse } from 'yaml'

function flatten(dict: Record<string, unknown>, prefix = '', out = new Map<string, string>()): Map<string, string> {
  for (const [key, value] of Object.entries(dict)) {
    const path = prefix
      ? `${prefix}.${key}`
      : key
    if (value !== null && typeof value === 'object' && !Array.isArray(value))
      flatten(value as Record<string, unknown>, path, out)
    else
      out.set(path, String(value))
  }
  return out
}

function loadLocale(locale: string): Map<string, string> {
  const raw = readFileSync(`locales/${locale}.yaml`, 'utf-8')
  return flatten(parse(raw) as Record<string, unknown>)
}

function placeholders(template: string): string[] {
  return [
    ...template.matchAll(/\{(\w+)\}/g),
  ].map(match => match[1]).sort()
}

const en = loadLocale('en')

describe('locale parity', () => {
  it.each(['zh-CN', 'zh-TW'])('%s has exactly the keys of en', (locale) => {
    expect([
      ...loadLocale(locale).keys(),
    ].sort()).toEqual([
      ...en.keys(),
    ].sort())
  })

  it.each(['zh-CN', 'zh-TW'])('%s uses the same placeholders per key as en', (locale) => {
    const messages = loadLocale(locale)
    for (const [key, template] of en) {
      expect(placeholders(messages.get(key) ?? ''), key).toEqual(placeholders(template))
    }
  })
})
