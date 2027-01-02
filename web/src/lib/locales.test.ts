import { describe, expect, it } from 'vitest'
import en from '../locales/en'
import { flagOf } from './flags'

const files = import.meta.glob<{ default: typeof en }>('../locales/*.ts', { eager: true })
const locales = Object.entries(files).map(
  ([path, file]) => [path.split('/').pop()!.slice(0, -3), file.default] as const,
)

/** Every message with its address, like "done.mute". */
function messages(value: unknown, at = ''): [string, unknown][] {
  if (typeof value !== 'object' || value === null) return [[at, value]]
  return Object.entries(value).flatMap(([key, v]) => messages(v, at ? `${at}.${key}` : key))
}
const english = new Map(messages(en))

describe.each(locales)('the texts in %s', (code, texts) => {
  const all = new Map(messages(texts))

  it('say everything that the English ones say, and nothing else', () => {
    expect([...all.keys()].sort()).toEqual([...english.keys()].sort())
  })

  it('leave nothing empty', () => {
    expect([...all].filter(([, v]) => typeof v === 'string' && !v.trim())).toEqual([])
  })

  it('name whoever a message is about', () => {
    for (const [key, message] of all) {
      if (typeof message !== 'function') continue
      const source = english.get(key) as (...args: unknown[]) => string
      for (const value of ['Maya', 5]) {
        const told = source(value, value, true).includes(String(value))
        if (told) expect(message(value, value, true), key).toContain(String(value))
      }
    }
  })

  it('has a headline of two short lines and a flag', () => {
    expect(texts.headline).toHaveLength(2)
    for (const line of texts.headline) expect(line.length).toBeLessThan(30)
    expect(flagOf(code)).toBeTruthy()
  })
})
