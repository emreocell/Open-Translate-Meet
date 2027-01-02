import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { describe, expect, it } from 'vitest'
import { BACKGROUNDS, backgroundFrom, isMoving } from './choices'
import { readModel, type Model } from './model'
import { LEVELS, Pace } from './pace'

const load = (name: string): Model => {
  const file = createRequire(import.meta.url).resolve(`@mediapipe/selfie_segmentation/${name}`)
  return readModel(new Uint8Array(readFileSync(file)).buffer)
}

describe('a choice', () => {
  it('that nobody knows is no background, and never an exposed room by mistake', () => {
    expect(backgroundFrom('strong')).toBe('strong')
    expect(backgroundFrom('constructor')).toBe('none')
    expect(backgroundFrom(null)).toBe('none')
    // From a newer version: somebody wanted something in front of their room.
    expect(backgroundFrom('castle')).toBe('strong')
  })

  it('moves only when it says so', () => {
    expect(BACKGROUNDS.filter(isMoving)).toEqual(['flow', 'lights', 'aurora', 'night'])
  })
})

describe('the model', () => {
  it.each([
    ['selfie_segmentation_landscape.tflite', 256, 144],
    ['selfie_segmentation.tflite', 256, 256],
  ])(
    '%s takes a small picture and gives one value for each of its points',
    (name, width, height) => {
      const model = load(name)
      expect(model.shapes[model.input]).toEqual({ width, height, depth: 3 })
      expect(model.shapes[model.output]).toEqual({ width, height, depth: 1 })
    },
  )

  it('is a chain in which everything is there before it is used', () => {
    const { steps, input, output } = load('selfie_segmentation_landscape.tflite')
    const there = new Set([input])
    for (const step of steps) {
      for (const id of step.from) expect(there.has(id)).toBe(true)
      there.add(step.to)
    }
    expect(there.has(output)).toBe(true)
    // What only bends the values of the step before it costs no step of its own.
    expect(steps.length).toBeLessThan(125)
  })

  it('has weights for every kernel', () => {
    const { steps, shapes } = load('selfie_segmentation_landscape.tflite')
    for (const { kind, from, to, kernel } of steps) {
      if (!kernel) continue
      const [input, output] = [shapes[from[0]!]!.depth, shapes[to]!.depth]
      const pairs = kind === 'conv' ? input * output : input
      expect(kernel.weights).toHaveLength(kernel.size ** 2 * pairs)
      expect(kernel.bias).toHaveLength(output)
    }
    expect(steps[0]!.kernel).toMatchObject({ size: 3, stride: 2, pad: [0, 0] })
  })

  it('is refused when it is broken or something else', () => {
    expect(() => readModel(new ArrayBuffer(0))).toThrow()
    expect(() =>
      readModel(new TextEncoder().encode('<!doctype html><p>Not found').buffer),
    ).toThrow()
  })
})

describe('the pace', () => {
  const run = (pace: Pace, ms: number, frames: number) => {
    const said = new Set<string>()
    for (let i = 0; i < frames; i++) {
      const word = pace.took(ms)
      if (word) said.add(word)
    }
    return [...said]
  }

  it('leaves a fast device alone', () => {
    const pace = new Pace()
    expect(run(pace, 9, 2000)).toEqual([])
    expect(pace.level).toBe(LEVELS[0])
  })

  it('does not judge the first pictures, for which everything is still being prepared', () => {
    const pace = new Pace()
    expect(run(pace, 400, 5)).toEqual([])
    run(pace, 9, 200)
    expect(pace.level).toBe(LEVELS[0])
  })

  it('asks for less, and gives up only when that does not help', () => {
    const pace = new Pace()
    expect(run(pace, 50, 60)).toEqual(['less'])
    expect(pace.level.edge).toBeLessThan(LEVELS[0]!.edge)
    expect(run(pace, 60, 300)).toEqual(['less'])
    expect(pace.level).toBe(LEVELS.at(-1))
    // 16 pictures a second are fewer than hoped for, but fine
    expect(run(pace, 60, 300)).toEqual([])
    expect(run(pace, 220, 100)).toEqual(['slow'])
  })

  it('helps within a few seconds, however slow it is, but does not give up that soon', () => {
    const pace = new Pace()
    // Three pictures a second
    expect(run(pace, 330, 16)).toEqual(['less'])
    expect(run(pace, 330, 32)).toEqual(['less'])
    expect(pace.level).toBe(LEVELS.at(-1))
    expect(run(pace, 330, 30)).toEqual([])
    expect(run(pace, 330, 30)).toEqual(['slow'])
  })

  it('counts a quick and a slow picture as two normal ones', () => {
    const pace = new Pace()
    for (let i = 0; i < 300; i++) pace.took(i % 2 ? 45 : 5)
    expect(pace.level).toBe(LEVELS[0])
  })

  it('forgives one slow picture', () => {
    const pace = new Pace()
    for (let i = 0; i < 20; i++) {
      run(pace, 9, 60)
      run(pace, 300, 1)
    }
    expect(pace.level).toBe(LEVELS[0])
  })

  it('comes back when the computer has time again, but does not go back and forth', () => {
    const pace = new Pace()
    run(pace, 50, 60)
    expect(run(pace, 8, 600)).toEqual(['more'])
    expect(pace.level).toBe(LEVELS[0])
    // The same again: now it waits longer.
    run(pace, 50, 60)
    expect(run(pace, 8, 300)).toEqual([])
    expect(run(pace, 8, 600)).toEqual(['more'])
  })
})
