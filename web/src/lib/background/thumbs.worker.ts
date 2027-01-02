// Small pictures of the built-in backgrounds for the picker. Building a scene takes the graphics
// driver up to half a second, which the page must not feel.
import type { Theme } from '../themes'
import { isMoving, type Scene } from './choices'
import { prepare } from './gl'
import { SceneBrush } from './scenes'

export interface ThumbOrder {
  names: Scene[]
  theme: Theme
  still: boolean
  width: number
  height: number
}
export type Thumb = { name: Scene; picture: ImageBitmap }

const PAUSE = 80

onmessage = async ({ data }: MessageEvent<ThumbOrder>) => {
  const { names, theme, still, width, height } = data
  const canvas = new OffscreenCanvas(width, height)
  const gl = prepare(canvas)
  if (!gl) return
  gl.viewport(0, 0, width, height)
  const began = performance.now()
  const show = (name: Scene, brush: SceneBrush, time: number) => {
    brush.paint(null, width, height, time, theme)
    const picture = canvas.transferToImageBitmap()
    postMessage({ name, picture } satisfies Thumb, { transfer: [picture] })
  }
  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
  const moving: [Scene, SceneBrush][] = []
  const waiting = new Map(names.map((name) => [name, new SceneBrush(gl, name)]))
  while (waiting.size) {
    for (const [name, brush] of waiting) {
      if (!brush.ready) continue
      waiting.delete(name)
      show(name, brush, 0)
      if (isMoving(name) && !still) moving.push([name, brush])
    }
    await sleep(10)
  }
  // Faster than behind a person: people look at these for a moment only.
  while (moving.length) {
    for (const [name, brush] of moving) show(name, brush, (performance.now() - began) / 400)
    await sleep(PAUSE)
  }
}
