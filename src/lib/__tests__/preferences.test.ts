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
    const repaired = sanitizePreferences(prefs)
    expect(prefs.statusBarItem).toBe('system')
    expect(prefs.updateInterval).toBe(2000)
    expect(repaired).toEqual({ statusBarItem: 'system' })
  })

  it('resets out-of-range, fractional, or non-finite updateInterval values to default', () => {
    for (const invalid of [
      0,
      100,
      1500.5,
      86_400_000,
      Number.NaN,
      Number.POSITIVE_INFINITY,
    ]) {
      const prefs = {
        statusBarItem: 'heatpipe' as StatusBarItem,
        updateInterval: invalid,
      }
      const repaired = sanitizePreferences(prefs)
      expect(prefs.statusBarItem).toBe('heatpipe')
      expect(prefs.updateInterval).toBe(DEFAULT_UPDATE_INTERVAL)
      expect(repaired).toEqual({ updateInterval: DEFAULT_UPDATE_INTERVAL })
    }
  })

  it('preserves valid boundary intervals and status bar items without reporting repairs', () => {
    for (const interval of [MIN_UPDATE_INTERVAL, MAX_UPDATE_INTERVAL]) {
      const prefs = {
        statusBarItem: 'screen' as StatusBarItem,
        updateInterval: interval,
        animationsEnabled: true,
        statusBarShowCharging: false,
        hideOnStartup: true,
      }
      const repaired = sanitizePreferences(prefs)
      expect(prefs.statusBarItem).toBe('screen')
      expect(prefs.updateInterval).toBe(interval)
      expect(prefs.hideOnStartup).toBe(true)
      expect(repaired).toEqual({})
    }
  })

  it('resets non-boolean startup and display flags to defaults', () => {
    const prefs = {
      statusBarItem: 'system' as StatusBarItem,
      updateInterval: DEFAULT_UPDATE_INTERVAL,
      animationsEnabled: 'yes' as unknown as boolean,
      statusBarShowCharging: 1 as unknown as boolean,
      hideOnStartup: 'true' as unknown as boolean,
    }
    const repaired = sanitizePreferences(prefs)
    expect(prefs.animationsEnabled).toBe(true)
    expect(prefs.statusBarShowCharging).toBe(true)
    expect(prefs.hideOnStartup).toBe(false)
    expect(repaired).toEqual({
      animationsEnabled: true,
      statusBarShowCharging: true,
      hideOnStartup: false,
    })
  })
})
