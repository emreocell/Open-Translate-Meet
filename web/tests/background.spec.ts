import AxeBuilder from '@axe-core/playwright'
import { readFileSync } from 'node:fs'
import { expect, phone, test, visitor, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.70' } })
// Without a graphics card every picture takes a while.
test.slow()

/** The drawn cameras show one strong color everywhere. The studio is a soft beige. */
type Seen = 'room' | 'studio' | 'green' | 'dark'

/** Writes down what every video on the page shows in a corner, picture by picture. */
function watch() {
  const seen: string[] = ((window as any).seen = [])
  const tracks: MediaStreamTrack[] = ((window as any).tracks = [])
  const devices = navigator.mediaDevices
  const open = devices.getUserMedia.bind(devices)
  devices.getUserMedia = async (wanted) => {
    const stream = await open(wanted)
    tracks.push(...stream.getVideoTracks())
    return stream
  }
  const known = new WeakSet<HTMLVideoElement>()
  const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 })
  const paint = canvas.getContext('2d', { willReadFrequently: true })!
  setInterval(() => {
    // Firefox reads the camera through a hidden one, which nobody sees.
    for (const video of document.querySelectorAll<HTMLVideoElement>('video:not([aria-hidden])')) {
      if (known.has(video)) continue
      known.add(video)
      const look = () => {
        video.requestVideoFrameCallback(look)
        paint.drawImage(video, 8, 8, 1, 1, 0, 0, 1, 1)
        const [r, g, b] = paint.getImageData(0, 0, 1, 1).data as unknown as [number, number, number]
        const light = Math.max(r, g, b)
        const strong = light - Math.min(r, g, b) > 60
        const what =
          strong && g > 200 && r < 60 && b < 60
            ? 'green'
            : strong
              ? 'room'
              : light > 90
                ? 'studio'
                : 'dark'
        if (seen.at(-1) !== what) seen.push(what)
      }
      video.requestVideoFrameCallback(look)
    }
  }, 20)
}
const seen = (page: Page): Promise<Seen[]> => page.evaluate(() => (window as any).seen)
const now = async (page: Page) => (await seen(page)).at(-1)
const live = (page: Page): Promise<number> =>
  page.evaluate(
    () => (window as any).tracks.filter((t: MediaStreamTrack) => t.readyState === 'live').length,
  )

const remember = (background: string) => {
  if (sessionStorage.remembered) return
  sessionStorage.remembered = '1'
  localStorage.setItem('otm:settings', JSON.stringify({ name: 'Ada', background }))
}

async function lobby(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
}
async function join(page: Page, name: string) {
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
}
const panel = (page: Page) => page.getByRole('dialog', { name: 'Background' })
async function pick(page: Page, name: string) {
  await page.getByRole('button', { name: 'Background', exact: true }).click()
  await panel(page).getByText(name, { exact: true }).click()
}

test.beforeEach(async ({ page, browserName }) => {
  // The CI has no graphics card. Chrome draws without one, but Firefox does not.
  if (process.env.CI && browserName === 'firefox') {
    const draws = () => !!document.createElement('canvas').getContext('webgl2')
    test.skip(!(await page.evaluate(draws)), 'Firefox has no WebGL here')
  }
  await page.addInitScript(watch)
})

test('the others see a background, and never the room before it', async ({ browser, page }) => {
  await page.addInitScript(remember, 'studio')
  await lobby(page)
  await expect.poll(() => now(page)).toBe('studio')
  await join(page, 'Ada')
  const bora = await visitor(browser)
  await bora.addInitScript(watch)
  await bora.goto(page.url())
  await bora.getByRole('button', { name: 'Camera', exact: true }).click()
  await join(bora, 'Bora')
  await bora.evaluate(() => ((window as any).seen.length = 0))
  await expect.poll(() => now(bora)).toBe('studio')

  await test.step('without one they see the room', async () => {
    await page.getByRole('button', { name: 'More' }).click()
    await page.getByRole('menuitem', { name: 'Camera and sound' }).click()
    await page.getByRole('dialog').getByText('None', { exact: true }).click()
    await expect.poll(() => now(bora)).toBe('room')
  })
  await test.step('and from the next choice on no longer', async () => {
    await page.getByRole('dialog').getByText('Studio', { exact: true }).click()
    await expect.poll(() => now(bora)).toBe('studio')
    await page.waitForTimeout(500)
    expect((await seen(bora)).filter((s) => s !== 'dark')).toEqual(['studio', 'room', 'studio'])
    expect(await bora.evaluate(() => (window as any).connections.length)).toBe(1)
  })
  await test.step('off gives the camera back', async () => {
    await page.keyboard.press('Escape')
    await page.locator('footer').getByRole('button', { name: 'Camera', exact: true }).click()
    await expect.poll(() => live(page)).toBe(0)
  })
})

test('a choice survives a reload, and the room stays hidden while it loads', async ({ page }) => {
  await lobby(page)
  await expect.poll(() => now(page)).toBe('room')
  await pick(page, 'Studio')
  await expect.poll(() => now(page)).toBe('studio')
  await page.reload()
  await expect.poll(() => now(page)).toBe('studio')
  expect(await seen(page)).not.toContain('room')
  await page.getByRole('button', { name: 'Background', exact: true }).click()
  await expect(panel(page).getByRole('radio', { name: 'Studio' })).toBeChecked()
})

test('a person stays in front of the background', async ({ page }) => {
  const file = readFileSync('scripts/people/maya-listening.webp').toString('base64')
  await page.addInitScript((source) => {
    const image = new Image()
    image.src = source
    const devices = navigator.mediaDevices
    const open = devices.getUserMedia.bind(devices)
    devices.getUserMedia = async (wanted = {}) => {
      if (!wanted.video) return open(wanted)
      await image.decode()
      const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 })
      const paint = canvas.getContext('2d')!
      setInterval(() => paint.drawImage(image, 0, 0, 1280, 720), 40)
      const sound = wanted.audio ? (await open({ audio: wanted.audio })).getTracks() : []
      return new MediaStream([...sound, ...canvas.captureStream(25).getTracks()])
    }
    /** How far the video is from the photo, at a point from 0 to 1 */
    ;(window as any).away = (x: number, y: number) => {
      const video = document.querySelector<HTMLVideoElement>('.picture video')!
      const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 })
      const paint = canvas.getContext('2d')!
      const color = (from: CanvasImageSource, w: number, h: number) => {
        paint.drawImage(from, x * w, y * h, w / 40, h / 40, 0, 0, 1, 1)
        return [...paint.getImageData(0, 0, 1, 1).data]
      }
      const a = color(video, video.videoWidth, video.videoHeight)
      const b = color(image, image.width, image.height)
      return Math.max(...a.map((value, i) => Math.abs(value - b[i]!)))
    }
  }, `data:image/webp;base64,${file}`)
  await page.addInitScript(remember, 'night')
  await lobby(page)
  await expect(page.locator('.picture video')).toBeVisible()
  const away = (x: number, y: number) =>
    page.evaluate(([x, y]) => (window as any).away(x, y), [x, y] as const)
  // Forehead, cheek and sweater
  await expect.poll(() => away(0.5, 0.35)).toBeLessThan(25)
  expect(await away(0.47, 0.55)).toBeLessThan(25)
  expect(await away(0.5, 0.95)).toBeLessThan(25)
  // The wall left and right of her
  expect(await away(0.9, 0.3)).toBeGreaterThan(60)
  expect(await away(0.08, 0.2)).toBeGreaterThan(60)
})

test('an own picture stays on the device until it is removed', async ({ page }) => {
  await lobby(page)
  await page.getByRole('button', { name: 'Background', exact: true }).click()
  const sent: string[] = []
  page.on('request', (request) => request.method() !== 'GET' && sent.push(request.url()))
  const green = await page.evaluate(() => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 3000, height: 1000 })
    const paint = canvas.getContext('2d')!
    paint.fillStyle = '#00ff00'
    paint.fillRect(0, 0, 3000, 1000)
    return canvas.toDataURL('image/png').split(',')[1]!
  })
  const files = panel(page).locator('input[type="file"]')
  await files.setInputFiles({
    name: 'green.png',
    mimeType: 'image/png',
    buffer: Buffer.from(green, 'base64'),
  })
  await expect(panel(page).getByRole('radio', { name: 'Own picture' })).toBeChecked()
  await expect.poll(() => now(page)).toBe('green')
  await page.reload()
  await expect.poll(() => now(page)).toBe('green')
  await page.getByRole('button', { name: 'Background', exact: true }).click()

  await test.step('something else says so', async () => {
    await files.setInputFiles({
      name: 'notes.png',
      mimeType: 'image/png',
      buffer: Buffer.from('no picture'),
    })
    await expect(panel(page).getByRole('alert')).toHaveText(/could not be opened/)
  })
  await panel(page).getByRole('button', { name: 'Remove picture' }).click()
  await expect(panel(page).getByRole('radio', { name: 'Strong blur' })).toBeChecked()
  await expect(panel(page).getByRole('button', { name: 'Own picture' })).toBeFocused()
  expect(sent).toEqual([])
})

test('a background that does not load turns the camera off and says so', async ({ page }) => {
  await page.route(/\.tflite/, (route) => route.abort())
  await page.addInitScript(remember, 'strong')
  await lobby(page)
  await expect(page.getByText('so your camera is off')).toBeVisible()
  expect(await seen(page)).toEqual([])
  expect(await live(page)).toBe(0)
  await page.getByRole('button', { name: 'Turn on without it' }).click()
  await expect.poll(() => now(page)).toBe('room')
})

test('the picker fits a small phone, and works by keyboard and screen reader', async ({
  browser,
}) => {
  const bora = await phone(browser, { width: 360, height: 640 })
  await bora.addInitScript(watch)
  await lobby(bora)
  await expect.poll(() => now(bora)).toBe('room')
  await pick(bora, 'Studio')
  await expect.poll(() => now(bora)).toBe('studio')

  const box = (await panel(bora).boundingBox())!
  const picture = (await bora.locator('.picture').boundingBox())!
  expect(box.x).toBeGreaterThanOrEqual(0)
  expect(box.x + box.width).toBeLessThanOrEqual(360)
  // The picture stays in sight.
  expect(box.y).toBeGreaterThanOrEqual(picture.y + picture.height)
  expect(box.y + box.height).toBeLessThanOrEqual(640)

  const { violations } = await new AxeBuilder({ page: bora })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze()
  expect(violations).toEqual([])

  await panel(bora).getByRole('radio', { name: 'Studio' }).focus()
  await bora.keyboard.press('ArrowRight')
  await expect(panel(bora).getByRole('radio', { name: 'Daylight' })).toBeChecked()
  await bora.keyboard.press('Escape')
  await expect(panel(bora)).toBeHidden()
  // The back camera gets the same background.
  await bora.getByRole('button', { name: 'Use the back camera' }).tap()
  await expect(bora.locator('.picture video')).toHaveCSS('scale', 'none')
  expect((await seen(bora)).filter((s) => s === 'room')).toHaveLength(1)
})
