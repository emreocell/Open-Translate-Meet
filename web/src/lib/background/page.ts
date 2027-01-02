// For browsers whose workers cannot take pictures from a camera: Firefox and Safari. The page reads
// them from a video element and paints into a canvas that is a camera for everybody else.
import type { Effect } from './effect'
import { loadModel } from './load'
import { Painter, type Setup } from './painter'
import { perform, TooSlow, type Shot, type Trouble } from './perform'

export function paintInPage(
  lens: MediaStreamTrack,
  setup: Setup,
  news: (news: 'ready' | Trouble) => void,
): Effect {
  const canvas = Object.assign(document.createElement('canvas'), { width: 16, height: 16 })
  const painter = new Painter(canvas, loadModel)
  painter.set(setup)
  const track = canvas.captureStream().getVideoTracks()[0]!

  const clock = new Worker(new URL('./nap.worker.ts', import.meta.url), { type: 'module' })
  // By number, as a short nap ends before a long one that began earlier.
  const waiting = new Map<number, () => void>()
  let naps = 0
  clock.onmessage = ({ data: id }: MessageEvent<number>) => {
    waiting.get(id)?.()
    waiting.delete(id)
  }
  const sleep = (ms: number) =>
    new Promise<void>((resolve) => {
      waiting.set(++naps, resolve)
      clock.postMessage({ id: naps, ms })
    })

  const video = document.createElement('video')
  Object.assign(video, { muted: true, playsInline: true, srcObject: new MediaStream([lens]) })
  // Safari shows nothing of a video that is not on the page.
  video.style.cssText =
    'position:fixed;inline-size:1px;block-size:1px;opacity:0;pointer-events:none'
  video.ariaHidden = 'true'
  document.body.append(video)
  void video.play().catch(() => {})

  let stopped = false
  let last = 0
  const next = async (): Promise<Shot | null> => {
    do {
      // Nobody reports new pictures to a hidden page, so then the clock sets the pace.
      if (document.hidden) await sleep(Math.max(1, last + 33 - performance.now()))
      else {
        const fresh = new Promise((resolve) => video.requestVideoFrameCallback(resolve))
        await Promise.race([fresh, sleep(100)])
      }
      if (stopped || lens.readyState === 'ended') return null
    } while (!video.videoWidth || video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA)
    last = performance.now()
    return { source: video, width: video.videoWidth, height: video.videoHeight }
  }

  const stop = () => {
    if (stopped) return
    stopped = true
    track.stop()
    video.srcObject = null
    video.remove()
    for (const resolve of waiting.values()) resolve()
    waiting.clear()
    clock.terminate()
    painter.stop()
  }

  let ready = false
  const show = () => {
    if (!ready) news('ready')
    ready = true
  }
  perform(painter, next, show, sleep)
    .then(() => {
      // The camera ended. Nobody has to wait for its first picture any longer.
      if (!stopped) news('failed')
    })
    .catch((error) => {
      if (stopped) return
      console.warn('The background stopped', error)
      news(error instanceof TooSlow ? 'slow' : 'failed')
    })
  return { track, set: (setup) => painter.set(setup), stop }
}
