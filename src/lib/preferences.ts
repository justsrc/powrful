import type { StatusBarItem } from '@/bindings'

// Keep in sync with MIN_INTERVAL / MAX_INTERVAL in src-tauri/src/local.rs.
export const DEFAULT_UPDATE_INTERVAL = 1500
export const MIN_UPDATE_INTERVAL = 500
export const MAX_UPDATE_INTERVAL = 60_000
export const VALID_STATUS_BAR_ITEMS: readonly StatusBarItem[] = ['system', 'screen', 'heatpipe']

export interface SanitizablePreferences {
  statusBarItem: StatusBarItem
  updateInterval: number
  animationsEnabled?: boolean
  statusBarShowCharging?: boolean
  hideOnStartup?: boolean
}

const BOOLEAN_DEFAULTS = {
  animationsEnabled: true,
  statusBarShowCharging: true,
  hideOnStartup: false,
} as const

/**
 * Repair stale or out-of-range preference values loaded from persisted state.
 * Returns only the fields that were modified.
 */
export function sanitizePreferences(prefs: SanitizablePreferences): Partial<SanitizablePreferences> {
  const repaired: Partial<SanitizablePreferences> = {}
  if (!VALID_STATUS_BAR_ITEMS.includes(prefs.statusBarItem)) {
    prefs.statusBarItem = 'system'
    repaired.statusBarItem = 'system'
  }
  if (!(Number.isInteger(prefs.updateInterval)
    && prefs.updateInterval >= MIN_UPDATE_INTERVAL
    && prefs.updateInterval <= MAX_UPDATE_INTERVAL)) {
    prefs.updateInterval = DEFAULT_UPDATE_INTERVAL
    repaired.updateInterval = DEFAULT_UPDATE_INTERVAL
  }
  for (const [key, fallback] of Object.entries(BOOLEAN_DEFAULTS) as [keyof typeof BOOLEAN_DEFAULTS, boolean][]) {
    if (key in prefs && typeof prefs[key] !== 'boolean') {
      prefs[key] = fallback
      repaired[key] = fallback
    }
  }
  return repaired
}
