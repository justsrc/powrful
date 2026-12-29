import type { Reactive, Ref } from 'vue'
import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick, reactive, ref } from 'vue'
import { useSetup } from '../useSetup'

interface MockPreference {
  theme: 'light' | 'dark' | 'system'
  language: string
  $tauri: {
    start: ReturnType<typeof vi.fn<() => Promise<void>>>
  }
}

const mockState = vi.hoisted(() => ({
  preferDark: undefined as unknown as Ref<boolean>,
  preferredLanguages: undefined as unknown as Ref<string[]>,
  locale: undefined as unknown as Ref<string>,
  preference: undefined as unknown as Reactive<MockPreference>,
  systemDark: false,
  preferenceListener: undefined as ((event: { payload: Record<string, unknown> }) => void) | undefined,
  unlistenSpy: vi.fn(),
  switchTheme: vi.fn(async (_theme: string) => {}),
  windowLoadedEmit: vi.fn(async () => {}),
  resolveStart: () => {},
}))

mockState.preferDark = ref(false)
mockState.preferredLanguages = ref<string[]>(['en-US'])
mockState.locale = ref('en')
mockState.preference = reactive<MockPreference>({
  theme: 'system',
  language: 'auto',
  $tauri: {
    start: vi.fn(() => new Promise<void>((resolve) => {
      mockState.resolveStart = resolve
    })),
  },
})

vi.mock('vue-i18n', () => ({
  useI18n: () => ({ locale: mockState.locale }),
}))

vi.mock('@vueuse/core', () => ({
  usePreferredDark: () => mockState.preferDark,
  usePreferredLanguages: () => mockState.preferredLanguages,
}))

vi.mock('@/stores/preference', () => ({
  usePreference: () => mockState.preference,
  startPreference: () => mockState.preference.$tauri.start(),
}))

vi.mock('@/bindings', () => ({
  commands: {
    switchTheme: mockState.switchTheme,
  },
  events: {
    preferenceEvent: {
      listen: vi.fn(async (cb: (event: { payload: Record<string, unknown> }) => void) => {
        mockState.preferenceListener = cb
        return mockState.unlistenSpy
      }),
    },
    windowLoadedEvent: {
      emit: mockState.windowLoadedEmit,
    },
  },
}))

function mountSetup() {
  const Harness = defineComponent({
    setup() {
      useSetup()
      return () => null
    },
  })
  return mount(Harness)
}

function finishStart(patch?: Partial<{ theme: 'light' | 'dark' | 'system', language: string }>) {
  if (patch)
    Object.assign(mockState.preference, patch)
  mockState.resolveStart()
}

async function flushAsync() {
  await Promise.resolve()
  await nextTick()
  await Promise.resolve()
}

describe('useSetup', () => {
  beforeEach(() => {
    mockState.preferDark.value = false
    mockState.preferredLanguages.value = ['en-US']
    mockState.locale.value = 'en'
    mockState.systemDark = false
    mockState.preferenceListener = undefined
    mockState.unlistenSpy.mockClear()
    mockState.switchTheme.mockReset().mockResolvedValue(undefined)
    mockState.windowLoadedEmit.mockClear()
    mockState.preference.theme = 'system'
    mockState.preference.language = 'auto'
    mockState.preference.$tauri.start.mockImplementation(() => new Promise<void>((resolve) => {
      mockState.resolveStart = resolve
    }))

    document.documentElement.classList.remove('dark')
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: vi.fn(() => ({
        get matches() {
          return mockState.systemDark
        },
      })),
    })
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('preserves browser locale on first launch and updates on auto/explicit preference changes', async () => {
    mockState.preferredLanguages.value = ['fr-FR', 'zh-Hant-TW', 'en-US']
    const wrapper = mountSetup()
    expect(mockState.locale.value).toBe('zh-TW')
    expect(mockState.windowLoadedEmit).toHaveBeenCalledTimes(1)

    finishStart()
    await flushAsync()
    expect(mockState.locale.value).toBe('zh-TW')

    mockState.preferenceListener?.({
      payload: { language: 'en-GB' },
    })
    await flushAsync()
    expect(mockState.locale.value).toBe('en')

    mockState.preference.language = 'auto'
    mockState.preferenceListener?.({
      payload: { language: 'auto' },
    })
    await flushAsync()
    expect(mockState.locale.value).toBe('zh-TW')

    wrapper.unmount()
  })

  it('deduplicates switchTheme calls and reads fresh system appearance when switching back to system', async () => {
    mockState.systemDark = true
    mockState.preferDark.value = false
    const wrapper = mountSetup()
    finishStart({ theme: 'light', language: 'en' })
    await flushAsync()

    expect(mockState.switchTheme).toHaveBeenCalledTimes(1)
    expect(mockState.switchTheme).toHaveBeenLastCalledWith('light')
    expect(document.documentElement.classList.contains('dark')).toBe(false)

    // PreferDark updates from OS or WebView should not invoke switchTheme when overriding theme.
    mockState.preferDark.value = true
    await flushAsync()
    expect(mockState.switchTheme).toHaveBeenCalledTimes(1)
    expect(document.documentElement.classList.contains('dark')).toBe(false)

    // Switching back to system resets native appearance first, then syncs from fresh matchMedia.
    mockState.preferDark.value = false
    await flushAsync()
    mockState.switchTheme.mockImplementationOnce(async () => {
      mockState.systemDark = true
      mockState.preferDark.value = true
    })

    mockState.preference.theme = 'system'
    await flushAsync()

    expect(mockState.switchTheme).toHaveBeenCalledTimes(2)
    expect(mockState.switchTheme).toHaveBeenLastCalledWith('system')
    expect(document.documentElement.classList.contains('dark')).toBe(true)

    // Subsequent system appearance flips update CSS without calling switchTheme again.
    mockState.systemDark = false
    mockState.preferDark.value = false
    await flushAsync()
    expect(mockState.switchTheme).toHaveBeenCalledTimes(2)
    expect(document.documentElement.classList.contains('dark')).toBe(false)

    wrapper.unmount()
    await flushAsync()
    expect(mockState.unlistenSpy).toHaveBeenCalledTimes(1)
  })

  it('ignores stale theme completions when a newer theme is applied before switchTheme resolves', async () => {
    let resolveFirst!: () => void
    mockState.switchTheme
      .mockResolvedValueOnce(undefined)
      .mockImplementationOnce(() => new Promise<void>((resolve) => {
        resolveFirst = resolve
      }))
      .mockResolvedValueOnce(undefined)

    const wrapper = mountSetup()
    finishStart({ theme: 'dark', language: 'en' })
    await flushAsync()

    expect(document.documentElement.classList.contains('dark')).toBe(true)

    mockState.preferenceListener?.({
      payload: { theme: 'light' },
    })
    await nextTick()
    expect(document.documentElement.classList.contains('dark')).toBe(false)

    mockState.preferenceListener?.({
      payload: { theme: 'dark' },
    })
    await nextTick()
    expect(document.documentElement.classList.contains('dark')).toBe(true)

    resolveFirst()
    await flushAsync()
    expect(document.documentElement.classList.contains('dark')).toBe(true)

    wrapper.unmount()
  })
})
