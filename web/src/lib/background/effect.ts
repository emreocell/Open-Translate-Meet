import type { News, Order } from './effect.worker'
import type { Setup } from './painter'
import type { Trouble } from './perform'

/** A camera that only shows finished pictures */
export interface Effect {
  readonly track: MediaStreamTrack
  set: (setup: Setup) => void
  /** Ends its track, but not the camera it came from */
  stop: () => void
}

interface Generator extends MediaStreamTrack {
  writable: WritableStream<VideoFrame>
}
interface Streams {
  MediaStreamTrackProcessor?: new (options: { track: MediaStreamTrack; maxBufferSize: number }) => {
    readable: ReadableStream<VideoFrame>
  }
  MediaStreamTrackGenerator?: new (options: { kind: 'video' }) => Generator
}

/** The model has to load, and some cameras need a moment for their first picture */
const PATIENCE = 20_000

function paintInWorker(
  lens: MediaStreamTrack,
  setup: Setup,
  { MediaStreamTrackProcessor: Processor, MediaStreamTrackGenerator: Generator }: Required<Streams>,
  news: (news: News) => void,
): Effect {
  const { readable: from } = new Processor({ track: lens, maxBufferSize: 1 })
  const track = new Generator({ kind: 'video' })
  const to = track.writable
  const worker = new Worker(new URL('./effect.worker.ts', import.meta.url), { type: 'module' })
  const tell = (order: Order, move: Transferable[] = []) => {
    const { picture } = 'setup' in order ? order.setup : {}
    worker.postMessage(order, picture ? [...move, picture] : move)
  }
  worker.onmessage = ({ data }: MessageEvent<News>) => news(data)
  worker.onerror = () => news('failed')
  tell({ type: 'start', from, to, setup }, [from, to] as Transferable[])
  return {
    track,
    set: (setup) => tell({ type: 'set', setup }),
    stop: () => {
      worker.onmessage = worker.onerror = null
      track.stop()
      tell({ type: 'stop' })
      // It ends itself. This is for one that hangs.
      setTimeout(() => worker.terminate(), 2000)
    },
  }
}

/**
 * Puts a background behind whoever `lens` shows. Resolves with the first finished picture, and
 * rejects when there is none. `trouble` tells what goes wrong after that.
 */
export async function startEffect(
  lens: MediaStreamTrack,
  setup: Setup,
  trouble: (why: Trouble) => void,
): Promise<Effect> {
  const streams = globalThis as Streams
  let ready = () => {}
  let failed: (error: Error) => void = () => {}
  const first = new Promise<void>((resolve, reject) => ([ready, failed] = [resolve, reject]))
  let started = false
  const news = (word: News) => {
    if (word === 'ready') ready()
    else if (started) trouble(word)
    else failed(new Error(word))
  }
  const effect =
    streams.MediaStreamTrackProcessor && streams.MediaStreamTrackGenerator
      ? paintInWorker(lens, setup, streams as Required<Streams>, news)
      : (await import('./page')).paintInPage(lens, setup, news)
  const timer = setTimeout(() => failed(new Error('No picture')), PATIENCE)
  try {
    await first
    started = true
    return effect
  } catch (error) {
    effect.stop()
    throw error
  } finally {
    clearTimeout(timer)
  }
}
