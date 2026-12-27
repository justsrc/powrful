import type { StatusBarItem } from '@/bindings'
import { describe, expect, it } from 'vitest'
import {
  DEFAULT_UPDATE_INTERVAL,
  MAX_UPDATE_INTERVAL,
  MIN_UPDATE_INTERVAL,
  sanitizePreferences,
} from '../preferences'

describe('sanitizePreferences', () => {
  it('resets obsolete or invalid statusBarItem values to system', () => {
    const prefs = {
      statusBarItem: 'none' as unknown as StatusBarItem,
      updateInterval: 2000,
    }
    sanitizePreferences(prefs)
    expect(prefs.statusBarItem).toBe('system')
    expect(prefs.updateInterval).toBe(2000)
  })

  it('resets out-of-range, fractional, or non-finite updateInterval values to default', () => {
    for (const invalid of [0, 100, 1500.5, 86_400_000, Number.NaN, Number.POSITIVE_INFINITY]) {
      const prefs = {
        statusBarItem: 'heatpipe' as StatusBarItem,
        updateInterval: invalid,
      }
      sanitizePreferences(prefs)
      expect(prefs.statusBarItem).toBe('heatpipe')
      expect(prefs.updateInterval).toBe(DEFAULT_UPDATE_INTERVAL)
    }
  })

  it('preserves valid boundary intervals and status bar items', () => {
    for (const interval of [MIN_UPDATE_INTERVAL, MAX_UPDATE_INTERVAL]) {
      const prefs = {
        statusBarItem: 'screen' as StatusBarItem,
        updateInterval: interval,
      }
      sanitizePreferences(prefs)
      expect(prefs.statusBarItem).toBe('screen')
      expect(prefs.updateInterval).toBe(interval)
    }
  })
})
