import { describe, expect, it } from 'vitest'
import type { Call } from './call.svelte'
import { settings } from './settings.svelte'
import { volumeOf } from './volume'

const call = (own: number, state = 'live') =>
  ({
    interpreters: new Map([[2, { state, same: false }]]),
    features: { speech: true },
    loudness: (id: number) => (id === 2 ? own : 1),
  }) as unknown as Call

describe('how loud somebody is, here and in a recording', () => {
  it('follows what this person chose for them', () => {
    expect(volumeOf(call(1), 2, 'interpreter')).toBe(1)
    for (const track of ['mic', 'interpreter', 'screenAudio'] as const) {
      expect(volumeOf(call(0), 2, track)).toBe(0)
      expect(volumeOf(call(0), 3, track)).toBe(1)
    }
    expect(volumeOf(call(0.5, 'failed'), 2, 'mic')).toBe(0.5)
  })

  it('leaves the original under the interpreter, in the same proportion', () => {
    expect(volumeOf(call(1), 2, 'mic')).toBe(settings.original)
    expect(volumeOf(call(0.5), 2, 'mic')).toBe(settings.original * 0.5)
  })
})
