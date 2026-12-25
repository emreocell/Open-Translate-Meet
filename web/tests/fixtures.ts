import { test as base, type Browser, type BrowserContext, type Page } from '@playwright/test'

interface Phone {
  /** How often a camera was opened */
  asked: number
  /** The back camera does not open */
  broken?: boolean
}

/**
 * The fake camera of browsers comes and goes on some machines, so a drawn one takes its place. The
 * microphone stays the browser's own, which plays a beep.
 */
function prepare() {
  // Kept for the tests, which read the connection's statistics.
  const connections: RTCPeerConnection[] = ((window as any).connections = [])
  window.RTCPeerConnection = class extends RTCPeerConnection {
    constructor(config?: RTCConfiguration) {
      super(config)
      connections.push(this)
    }
  }
  const devices = navigator.mediaDevices
  if (!devices) return
  const real = devices.getUserMedia.bind(devices)
  const phone = () => (window as any).phone as Phone | undefined
  const cameras = ['Front Camera', 'Back Camera'].map(
    (label, i) =>
      ({ kind: 'videoinput', deviceId: i ? 'back' : 'front', groupId: '', label }) as const,
  )
  const list = devices.enumerateDevices.bind(devices)
  devices.enumerateDevices = async () => {
    const found = await list()
    if (!phone()) return found
    const others = found.filter((d) => d.kind !== 'videoinput')
    return [...others, ...cameras.map((c) => ({ ...c, toJSON: () => c }))]
  }
  let open: MediaStreamTrack | undefined
  /** Like an iPhone: a front camera in shades of blue, one on the back in orange, one at a time. */
  const phoneCamera = (video: MediaTrackConstraints | boolean, broken: boolean) => {
    const { facingMode, deviceId } = (video === true ? {} : video) as any
    const facing =
      facingMode?.exact ??
      facingMode?.ideal ??
      (deviceId?.ideal === 'back' ? 'environment' : 'user')
    if (open && open.readyState === 'live') {
      open.stop()
      open.dispatchEvent(new Event('ended'))
    }
    if (broken && facing === 'environment') throw new DOMException('', 'OverconstrainedError')
    const canvas = Object.assign(document.createElement('canvas'), { width: 720, height: 1280 })
    const paint = canvas.getContext('2d')!
    let step = 0
    setInterval(() => {
      paint.fillStyle = `hsl(${(facing === 'user' ? 215 : 25) + (step++ % 12)} 80% 50%)`
      paint.fillRect(0, 0, 720, 1280)
    }, 40)
    open = canvas.captureStream(25).getVideoTracks()[0]!
    const id = facing === 'user' ? 'front' : 'back'
    open.getSettings = () => ({ width: 720, height: 1280, facingMode: facing, deviceId: id })
    return open
  }
  devices.getUserMedia = async (wanted = {}) => {
    const tracks: MediaStreamTrack[] = []
    if (wanted.audio) tracks.push(...(await real({ audio: wanted.audio })).getTracks())
    const mobile = phone()
    if (wanted.video && mobile) {
      mobile.asked++
      await new Promise((resolve) => setTimeout(resolve, 150))
      tracks.push(phoneCamera(wanted.video, !!mobile.broken))
    } else if (wanted.video) {
      const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 })
      const paint = canvas.getContext('2d')!
      let hue = 0
      setInterval(() => {
        paint.fillStyle = `hsl(${(hue += 5)} 50% 50%)`
        paint.fillRect(0, 0, 1280, 720)
      }, 40)
      tracks.push(...canvas.captureStream(25).getTracks())
    }
    return new MediaStream(tracks)
  }
}

/** A worker runs one test at a time, so these belong to the current one. */
const guests: BrowserContext[] = []

export const test = base.extend({
  page: async ({ page }, use) => {
    await page.addInitScript(prepare)
    await use(page)
    // Playwright cannot close Firefox while a mini window is open.
    await page
      .evaluate(() => (window as any).documentPictureInPicture?.window?.close())
      .catch(() => {})
    // Otherwise they stay in their meetings, with video, until the last test is over.
    await Promise.all(guests.splice(0).map((guest) => guest.close()))
  },
})

/** Somebody else, with a browser profile of their own. */
export async function visitor(browser: Browser): Promise<Page> {
  const context = await browser.newContext()
  guests.push(context)
  const page = await context.newPage()
  await page.addInitScript(prepare)
  return page
}

/** Somebody with a phone in their hand, which has a camera on each side. */
export async function phone(
  browser: Browser,
  options: { broken?: boolean; width?: number; height?: number; locale?: string } = {},
): Promise<Page> {
  const { broken = false, width = 375, height = 812, locale = 'en-US' } = options
  const context = await browser.newContext({
    viewport: { width, height },
    hasTouch: true,
    isMobile: true,
    deviceScaleFactor: 2,
    locale,
  })
  guests.push(context)
  const page = await context.newPage()
  await page.addInitScript((broken) => {
    ;(window as any).phone = { asked: 0, broken }
    // Phones can neither share their screen nor open a window above others.
    delete (window as any).documentPictureInPicture
    delete (MediaDevices.prototype as any).getDisplayMedia
  }, broken)
  await page.addInitScript(prepare)
  return page
}

/** Picks from one of our own lists, like people do. */
export async function choose(page: Page, label: string, value: string) {
  await page.getByRole('combobox', { name: label, exact: true }).click()
  await page.locator(`[role="option"][data-value="${value}"]:visible`).click()
}

/** Firefox processes no sound on a computer without a sound output. The CI has one, so there it must. */
export const processesSound = async (page: Page) =>
  !!process.env.CI ||
  (await page.evaluate(async () => {
    const context = new AudioContext()
    void context.resume()
    await new Promise((resolve) => setTimeout(resolve, 1000))
    const { currentTime } = context
    await context.close()
    return currentTime > 0
  }))

export { expect } from '@playwright/test'
export type { Browser, Page } from '@playwright/test'
