// Paints away from the page, which goes on when the tab is in the background and never makes the
// page itself wait.
import { loadModel } from './load'
import { Painter, type Setup } from './painter'
import { perform, TooSlow, type Shot, type Trouble } from './perform'

export type Order =
  | {
      type: 'start'
      from: ReadableStream<VideoFrame>
      to: WritableStream<VideoFrame>
      setup: Setup
    }
  | { type: 'set'; setup: Setup }
  | { type: 'stop' }
export type News = 'ready' | Trouble

const say = (news: News) => postMessage(news)
const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms))
let painter: Painter | undefined
let reader: ReadableStreamDefaultReader<VideoFrame> | undefined

async function start({ from, to, setup }: Order & { type: 'start' }) {
  const writer = to.getWriter()
  reader = from.getReader()
  try {
    painter = new Painter(new OffscreenCanvas(16, 16), loadModel)
    painter.set(setup)
    const { canvas } = painter
    let ready = false
    let broken: unknown = null
    const next = async (): Promise<(Shot & { source: VideoFrame }) | null> => {
      const { value: frame } = await reader!.read()
      if (!frame) return null
      const { displayWidth: width, displayHeight: height } = frame
      return { source: frame, width, height, close: () => frame.close() }
    }
    await perform(
      painter,
      next,
      ({ source: { timestamp } }) => {
        const finished = new VideoFrame(canvas, { timestamp, alpha: 'discard' })
        // The writer closes it. Nobody waits for that: it takes longer than the whole painting,
        // and a track never holds up the one who writes.
        writer.write(finished).catch((error) => (broken = error))
        if (broken) throw broken
        if (!ready) say('ready')
        ready = true
      },
      sleep,
    )
    // The camera ended. Nobody has to wait for its first picture any longer.
    say('failed')
  } catch (error) {
    console.warn('The background stopped', error)
    say(error instanceof TooSlow ? 'slow' : 'failed')
  } finally {
    await Promise.allSettled([reader.cancel(), writer.close()])
    painter?.stop()
    close()
  }
}

onmessage = ({ data }: MessageEvent<Order>) => {
  if (data.type === 'start') void start(data)
  else if (data.type === 'set') painter?.set(data.setup)
  else void reader?.cancel()
}
