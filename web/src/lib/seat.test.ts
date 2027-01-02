import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Kept } from './seat'

const kept: Kept = {
  room: 'abc-defg-hij',
  at: 1_000_000,
  tab: 'one',
  seat: {
    resume: 'token',
    hello: { name: 'Ada', lang: 'en', interpret: true, captions: true },
    had: { mic: true, camera: false, screen: false },
  },
  mic: true,
  camera: false,
  panel: null,
}

/** The locks of one browser. Each tab is a fresh copy of the module. */
function browser() {
  const taken = new Map<string, () => void>()
  const waiting: (() => void)[] = []
  const request = (name: string, options: { signal?: AbortSignal }, run: () => unknown) =>
    new Promise((resolve, reject) => {
      const enter = () => {
        if (options.signal?.aborted) return
        if (taken.has(name)) return void waiting.push(enter)
        taken.set(name, () => {
          taken.delete(name)
          waiting.splice(0).forEach((w) => w())
        })
        resolve(run())
      }
      options.signal?.addEventListener('abort', () => reject(options.signal!.reason))
      enter()
    })
  return { locks: { request }, close: (tab: string) => taken.get(`otm:tab:${tab}`)?.() }
}
const tab = async () => (vi.resetModules(), import('./seat'))

let type = 'reload'
beforeEach(() => {
  type = 'reload'
  const store = new Map<string, string>()
  vi.stubGlobal('sessionStorage', {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => store.set(key, value),
    removeItem: (key: string) => store.delete(key),
  })
  vi.spyOn(performance, 'getEntriesByType').mockImplementation(() => [{ type }] as any)
  return () => vi.restoreAllMocks()
})

describe('what a page leaves for itself', () => {
  it('is taken once, by the same meeting, and soon', async () => {
    const { keep, take } = await tab()
    keep(kept)
    expect(take('abc-defg-hij', kept.at + 5000)).toEqual(kept)
    expect(take('abc-defg-hij', kept.at + 5000)).toBeNull()
    keep(kept)
    expect(take('xyz-defg-hij', kept.at + 5000)).toBeNull()
    // Gone for good, so a later visit of the right meeting finds nothing either.
    expect(take('abc-defg-hij', kept.at + 5000)).toBeNull()
    keep(kept)
    expect(take('abc-defg-hij', kept.at + 600_000)).toBeNull()
    sessionStorage.setItem('otm:seat', '{"room":"abc-defg-hij"')
    expect(take('abc-defg-hij', kept.at)).toBeNull()
  })

  it('stays out of reach where storage is blocked', async () => {
    vi.stubGlobal('sessionStorage', undefined)
    const { keep, take } = await tab()
    keep(kept)
    expect(take('abc-defg-hij', kept.at)).toBeNull()
  })
})

describe('the seat of a tab', () => {
  it('belongs to nobody else while that tab lives', async () => {
    const { locks, close } = browser()
    vi.stubGlobal('navigator', { locks })
    const first = await tab()
    first.hold()
    const copy = await tab()
    type = 'navigate'
    expect(await copy.claim({ ...kept, tab: first.tabName() })).toBe(false)
    // The lock of a page that loads again is free a moment later.
    type = 'reload'
    const next = await tab()
    const back = next.claim({ ...kept, tab: first.tabName() })
    setTimeout(() => close(first.tabName()), 50)
    expect(await back).toBe(true)
    expect(next.tabName()).toBe(first.tabName())
    expect(await (await tab()).claim({ ...kept, tab: next.tabName() })).toBe(false)
  })

  it('comes back only with a reload where there are no locks', async () => {
    vi.stubGlobal('navigator', {})
    const { claim } = await tab()
    expect(await claim(kept)).toBe(true)
    type = 'navigate'
    expect(await claim(kept)).toBe(false)
  })
})
