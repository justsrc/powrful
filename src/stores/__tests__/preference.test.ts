import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp } from 'vue'
import { DEFAULT_UPDATE_INTERVAL } from '@/lib/preferences'
import { startPreference, usePreference, usePreferenceAsync } from '../preference'

const mockEmit = vi.hoisted(() => vi.fn(async () => {}))
const mockStart = vi.hoisted(() => vi.fn<() => Promise<void>>())

vi.mock('@/bindings', () => ({
  events: {
    preferenceEvent: {
      emit: mockEmit,
    },
  },
}))

describe('startPreference', () => {
  beforeEach(() => {
    const pinia = createPinia()
    pinia.use(() => ({
      $tauri: { start: mockStart } as any,
    }))
    createApp({}).use(pinia)
    setActivePinia(pinia)
    mockEmit.mockReset().mockResolvedValue(undefined)
    mockStart.mockReset()
  })

  it('waits for initial load before resolving concurrent callers', async () => {
    const preference = usePreference()
    let enabled = false
    let resolveLoad!: () => void

    // Mirror BaseStore.start(): duplicate calls while load is in flight resolve immediately.
    mockStart.mockImplementation(() => {
      if (enabled)
        return Promise.resolve()
      enabled = true
      return new Promise<void>((resolve) => {
        resolveLoad = () => {
          Object.assign(preference, {
            statusBarItem: 'none',
            updateInterval: 86_400_000,
          })
          resolve()
        }
      })
    })

    const first = startPreference(preference)
    const { isLoading } = usePreferenceAsync()
    let secondResolved = false
    const second = startPreference(preference).then(() => {
      secondResolved = true
    })

    await Promise.resolve()
    await Promise.resolve()
    expect(isLoading.value).toBe(true)
    expect(secondResolved).toBe(false)
    expect(mockStart).toHaveBeenCalledTimes(1)

    resolveLoad()
    await Promise.all([first, second])

    expect(isLoading.value).toBe(false)
    expect(secondResolved).toBe(true)
    expect(preference.statusBarItem).toBe('system')
    expect(preference.updateInterval).toBe(DEFAULT_UPDATE_INTERVAL)
    expect(mockEmit).toHaveBeenCalledWith({ statusBarItem: 'system' })
    expect(mockEmit).toHaveBeenCalledWith({ updateInterval: DEFAULT_UPDATE_INTERVAL })
  })

  it('does not emit events when hydrated values are valid and clears cache on failure', async () => {
    const preference = usePreference()
    let attempts = 0

    mockStart.mockImplementation(async () => {
      attempts++
      if (attempts === 1)
        throw new Error('load failed')
      Object.assign(preference, {
        statusBarItem: 'screen',
        updateInterval: 2000,
        hideOnStartup: true,
      })
    })

    await expect(startPreference(preference)).rejects.toThrow('load failed')
    await startPreference(preference)

    expect(attempts).toBe(2)
    expect(preference.statusBarItem).toBe('screen')
    expect(preference.updateInterval).toBe(2000)
    expect(preference.hideOnStartup).toBe(true)
    expect(mockEmit).not.toHaveBeenCalled()
  })

  it('repairs non-boolean hideOnStartup values and emits the reset event', async () => {
    const preference = usePreference()
    expect(preference.hideOnStartup).toBe(false)

    mockStart.mockImplementation(async () => {
      Object.assign(preference, {
        hideOnStartup: 'true' as unknown as boolean,
      })
    })

    await startPreference(preference)

    expect(preference.hideOnStartup).toBe(false)
    expect(mockEmit).toHaveBeenCalledWith({ hideOnStartup: false })
  })
})
