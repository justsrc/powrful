import type { StatusBarItem } from '@/bindings'

// Keep in sync with MIN_INTERVAL / MAX_INTERVAL in src-tauri/src/local.rs.
export const DEFAULT_UPDATE_INTERVAL = 1500
export const MIN_UPDATE_INTERVAL = 500
export const MAX_UPDATE_INTERVAL = 60_000
export const VALID_STATUS_BAR_ITEMS: readonly StatusBarItem[] = ['system', 'screen', 'heatpipe']

export interface SanitizablePreferences {
  statusBarItem: StatusBarItem
  updateInterval: number
}

/**
 * Repair stale or out-of-range preference values loaded from persisted state.
 */
export function sanitizePreferences(prefs: SanitizablePreferences): void {
  if (!VALID_STATUS_BAR_ITEMS.includes(prefs.statusBarItem))
    prefs.statusBarItem = 'system'
  if (!(Number.isInteger(prefs.updateInterval)
    && prefs.updateInterval >= MIN_UPDATE_INTERVAL
    && prefs.updateInterval <= MAX_UPDATE_INTERVAL)) {
    prefs.updateInterval = DEFAULT_UPDATE_INTERVAL
  }
}
