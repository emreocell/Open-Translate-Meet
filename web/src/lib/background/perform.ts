import { Pace } from './pace'
import type { Painter } from './painter'

/** Why a background stopped */
export type Trouble = 'failed' | 'slow'

export interface Shot {
  source: TexImageSource
  width: number
  height: number
  close?: () => void
}

export class TooSlow extends Error {}

/**
 * Takes one picture of the camera after the other until there is none. `show` hears only about
 * finished ones. A new one starts when the graphics card is done with the last, and always from the
 * latest picture, so a slow device shows fewer of them but never old ones.
 */
export async function perform<S extends Shot>(
  painter: Painter,
  next: () => Promise<S | null>,
  show: (shot: S) => unknown,
  sleep: (ms: number) => Promise<void>,
) {
  const pace = new Pace()
  for (;;) {
    const shot = await next()
    if (!shot) return
    const began = performance.now()
    let finished = false
    try {
      finished = painter.paint(shot.source, shot.width, shot.height, pace.level, began / 1000)
      if (finished) await show(shot)
    } finally {
      shot.close?.()
    }
    if (!finished) continue
    await painter.settled(sleep)
    if (pace.took(performance.now() - began) === 'slow') throw new TooSlow()
  }
}
