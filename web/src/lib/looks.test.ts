import { describe, expect, it } from 'vitest'
import { Looks } from './looks.svelte'
import { LARGEST, fit, shrink } from './still'

const ask = (token: number, over = {}) => ({
  token,
  agent: 7,
  by: 'Claude',
  screen: false,
  ...over,
})

function setup(picture: string | null = 'abc') {
  const sent: [number, string | undefined][] = []
  let taken = 0
  const looks = new Looks(
    async () => (taken++, picture),
    (token, image) => sent.push([token, image]),
  )
  return { looks, sent, taken: () => taken }
}
const settled = () => new Promise((resolve) => setTimeout(resolve))

describe('an AI that asks to look', () => {
  it('gets nothing until the person decides', async () => {
    const { looks, sent, taken } = setup()
    expect(looks.asked(ask(1))).toBe(true)
    await settled()
    expect([sent, taken()]).toEqual([[], 0])
    looks.refuse(1)
    await settled()
    expect([sent, taken()]).toEqual([[[1, undefined]], 0])
    expect(looks.open).toEqual([])
  })

  it('gets one picture for one yes', async () => {
    const { looks, sent } = setup()
    looks.asked(ask(1))
    looks.allow(1)
    // A second tap on the same button
    looks.allow(1)
    await settled()
    expect(sent).toEqual([[1, 'abc']])
    expect(looks.asked(ask(2))).toBe(true)
  })

  it('asks no more in this meeting, for this AI and this kind of picture only', async () => {
    const { looks, sent } = setup()
    looks.asked(ask(1))
    looks.allow(1, true)
    expect(looks.asked(ask(2))).toBe(false)
    await settled()
    expect(sent).toEqual([
      [1, 'abc'],
      [2, 'abc'],
    ])
    expect(looks.asked(ask(3, { screen: true }))).toBe(true)
    // The same name is not the same AI.
    expect(looks.asked(ask(4, { agent: 8 }))).toBe(true)
  })

  it('loses the permission when it is taken back, when it leaves, and with the meeting', () => {
    const { looks } = setup()
    const permit = (token: number) => {
      looks.asked(ask(token))
      looks.allow(token, true)
      expect(looks.passes).toHaveLength(1)
    }
    permit(1)
    looks.revoke(looks.passes[0]!)
    permit(2)
    looks.keep([1, 2])
    permit(3)
    looks.keep([1, 7])
    expect(looks.passes).toHaveLength(1)
    looks.forget()
    expect(looks.asked(ask(4))).toBe(true)
  })

  it('cannot be answered when the question is over', async () => {
    const { looks, sent } = setup()
    looks.asked(ask(1))
    looks.over(1)
    looks.allow(1, true)
    looks.refuse(1)
    await settled()
    expect([sent, looks.passes]).toEqual([[], []])
  })

  it('hears that the picture failed, which is not a no', async () => {
    const { looks, sent } = setup(null)
    looks.asked(ask(1))
    looks.allow(1)
    await settled()
    expect(sent).toEqual([[1, '']])
  })
})

describe('the size of a picture', () => {
  it('keeps the shape and never grows', () => {
    expect(fit(1920, 1080, 1280)).toEqual({ width: 1280, height: 720 })
    expect(fit(1080, 1920, 1280)).toEqual({ width: 720, height: 1280 })
    expect(fit(640, 480, 1280)).toEqual({ width: 640, height: 480 })
    expect(fit(5000, 2, 1000)).toEqual({ width: 1000, height: 1 })
  })

  it('gives up quality first, then size, until it fits', () => {
    const tries: [number, number][] = []
    const paint = (bytes: (width: number, quality: number) => number) =>
      shrink(1280, 720, (width, _, quality) => {
        tries.push([width, quality])
        return 'x'.repeat(Math.ceil((bytes(width, quality) * 4) / 3))
      })
    expect(paint(() => 1000)).toHaveLength(1334)
    expect(tries).toEqual([[1280, 0.8]])
    tries.length = 0
    const fine = paint((width, quality) => width * 720 * quality)!
    expect((fine.length * 3) / 4).toBeLessThanOrEqual(LARGEST)
    expect(tries[1]![1]).toBeLessThan(0.8)
    expect(tries.at(-1)![0]).toBeLessThanOrEqual(1280)
    tries.length = 0
    expect(paint(() => LARGEST * 2)).toBeNull()
    expect(tries.length).toBeLessThan(12)
  })
})
