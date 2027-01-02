import { readFile } from 'node:fs/promises'
import {
  choose,
  expect,
  phone,
  processesSound,
  test,
  visitor,
  type Browser,
  type Page,
} from './fixtures'

async function person(browser: Browser, url: string, name: string, language: string) {
  const page = await visitor(browser)
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await choose(page, 'Your language', language)
  await page.getByRole('button', { name: /Join now|Ask to join/ }).click()
  return page
}

async function newRoom(page: Page, options: { lobby?: boolean } = {}) {
  await page.goto('/')
  if (options.lobby) {
    await page.getByRole('button', { name: 'Options' }).click()
    await page.getByLabel('Approve each guest').check()
    await page.keyboard.press('Escape')
  }
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  return page.url()
}

/**
 * Video frames decoded during half a second. Counting drawn frames would be closer to the eye, but
 * browsers stop drawing windows that sit behind others.
 */
const frames = (page: Page) =>
  page.evaluate(async () => {
    const decoded = async () => {
      const stats = await (window as any).connections.at(-1).getStats()
      return [...stats.values()].reduce((sum, s) => sum + (s.framesDecoded ?? 0), 0)
    }
    const before = await decoded()
    await new Promise((resolve) => setTimeout(resolve, 500))
    return (await decoded()) - before
  })

/**
 * The loudest sound that comes out of one audio element within two seconds. The connection knows it,
 * also on machines without a sound card, where an AudioContext may never start.
 */
const loudness = (page: Page, track: string) =>
  page.locator(`audio[data-track="${track}"]`).evaluate(async (audio: HTMLAudioElement) => {
    const [sound] = (audio.srcObject as MediaStream | null)?.getAudioTracks() ?? []
    const connection = (window as any).connections.at(-1) as RTCPeerConnection
    const receiver = connection.getReceivers().find((r) => r.track.id === sound?.id)
    if (!receiver || audio.paused) return 0
    let peak = 0
    for (let i = 0; i < 20; i++) {
      await new Promise((resolve) => setTimeout(resolve, 100))
      for (const s of (await receiver.getStats()).values())
        if (s.type === 'inbound-rtp') peak = Math.max(peak, s.audioLevel ?? 0)
    }
    return peak
  })

test('two people see, hear and read each other in their own language', async ({
  browser,
  page,
}) => {
  const url = await newRoom(page)
  await page.getByLabel('Your name').fill('Ada')
  await choose(page, 'Your language', 'en')
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByText('You are the first one here.')).toBeVisible()

  const bora = await person(browser, url, 'Bora', 'tr')
  await expect(page.locator('.tile', { hasText: 'Bora' })).toBeVisible()

  await test.step('video flows both ways', async () => {
    for (const someone of [page, bora]) {
      await expect.poll(() => frames(someone)).toBeGreaterThan(3)
      await expect(someone.locator('.stage .tile video.ready')).toHaveCount(2)
    }
  })

  await test.step('the original voice and the interpreter arrive', async () => {
    await expect.poll(() => loudness(bora, 'mic')).toBeGreaterThan(0.01)
    await expect.poll(() => loudness(bora, 'interpreter')).toBeGreaterThan(0.01)
    await expect(bora.getByText('Interpreting into Türkçe')).toBeVisible()
    // The original steps back while the interpreter speaks.
    await expect
      .poll(() =>
        bora.locator('audio[data-track="mic"]').evaluate((a: HTMLAudioElement) => a.volume),
      )
      .toBeLessThan(0.3)
  })

  await test.step('captions are in the reader’s language', async () => {
    await expect(bora.locator('.captions')).toContainText('Günaydın, başlayalım mı?')
    await expect(page.locator('.captions')).toContainText('Good morning, shall we start?')
  })

  await test.step('chat is translated', async () => {
    await bora.getByRole('button', { name: 'Chat', exact: true }).click()
    await bora.getByLabel('Write a message').fill('Merhaba https://example.com/a.')
    await bora.keyboard.press('Enter')
    await page.getByRole('button', { name: /^Chat/ }).click()
    await expect(page.getByRole('button', { name: 'Show original' })).toBeVisible()
    await page.getByRole('button', { name: 'Show original' }).click()
    await expect(page.getByRole('log').getByText('Merhaba')).toBeVisible()
    await expect(page.getByRole('link', { name: 'https://example.com/a' })).toBeVisible()
  })

  await test.step('hands, muting and leaving are visible to others', async () => {
    await bora.getByRole('button', { name: 'Raise hand' }).click()
    await expect(page.locator('.tile', { hasText: 'Bora' }).getByText('Hand raised')).toBeAttached()
    await bora.getByRole('button', { name: 'Microphone' }).click()
    await expect(page.locator('.tile', { hasText: 'Bora' }).getByLabel('Muted')).toBeVisible()
    await bora.getByRole('button', { name: 'Leave' }).click()
    await expect(bora.getByRole('heading', { name: 'You left the meeting' })).toBeVisible()
    await expect(page.getByText('Bora left')).toBeVisible()
  })
})

test('a shared screen takes the stage', async ({ browser, page }) => {
  const url = await newRoom(page)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  // A drawn picture stands in for the screen, so the test needs neither a picker nor a desktop.
  await page.evaluate(() => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 1600, height: 900 })
    const paint = canvas.getContext('2d')!
    let hue = 0
    setInterval(() => {
      paint.fillStyle = `hsl(${(hue += 9)} 60% 50%)`
      paint.fillRect(0, 0, 1600, 900)
    }, 50)
    navigator.mediaDevices.getDisplayMedia = async () =>
      ((window as any).shared = canvas.captureStream(15))
  })
  const bora = await person(browser, url, 'Bora', 'en')
  await page.getByRole('button', { name: 'Share screen' }).click()
  await expect(bora.locator('.focus')).toContainText('Screen of Ada')
  await expect.poll(() => frames(bora)).toBeGreaterThan(3)
  const width = () => bora.locator('.focus video').evaluate((v: HTMLVideoElement) => v.videoWidth)
  await expect.poll(width).toBe(1600)
  await page.getByRole('button', { name: 'Share screen' }).click()
  await expect(bora.locator('.focus')).toHaveCount(0)

  await test.step('the button of the browser itself ends it too', async () => {
    await page.getByRole('button', { name: 'Share screen' }).click()
    await expect(bora.locator('.focus')).toContainText('Screen of Ada')
    await page.evaluate(() => {
      const [track] = (window as any).shared.getVideoTracks()
      track.stop()
      track.dispatchEvent(new Event('ended'))
    })
    await expect(bora.locator('.focus')).toHaveCount(0)
  })
})

test('the host decides who comes in and who stays', async ({ browser, page }) => {
  const url = await newRoom(page, { lobby: true })
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  const guest = await person(browser, url, 'Bora', 'en')
  await expect(guest.getByText('The host knows you are here.')).toBeVisible()
  // Once in the open panel, and as a notice when it is closed.
  await expect(page.getByRole('button', { name: 'Let in' })).toBeInViewport({ ratio: 1 })
  await page.getByRole('button', { name: /^People/ }).click()
  await expect(page.getByText('Bora wants to join')).toBeVisible()
  await page.getByRole('button', { name: 'Let in' }).click()
  await expect(guest.locator('.tile', { hasText: 'Ada' })).toBeVisible()

  await page.getByRole('button', { name: /^People/ }).click()
  await page.locator('aside').getByRole('button', { name: 'Actions for Bora' }).click()
  await page.getByRole('menuitem', { name: 'Remove' }).click()
  await page.getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(guest.getByRole('heading', { name: 'The host removed you' })).toBeVisible()
})

test('a meeting survives a lost connection', async ({ browser, page }) => {
  const url = await newRoom(page)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  // Taps the socket, to cut it from the outside.
  const bora = await visitor(browser)
  await bora.addInitScript(() => {
    const Real = WebSocket
    ;(window as any).sockets = []
    window.WebSocket = class extends Real {
      constructor(url: string) {
        super(url)
        ;(window as any).sockets.push(this)
      }
    } as typeof WebSocket
  })
  await bora.goto(url)
  await bora.getByLabel('Your name').fill('Bora')
  await bora.getByRole('button', { name: 'Join now' }).click()
  await expect.poll(() => frames(page)).toBeGreaterThan(3)
  await bora.evaluate(() => (window as any).sockets.at(-1).close())
  await expect.poll(() => bora.evaluate(() => (window as any).sockets.length)).toBe(2)
  await expect.poll(() => frames(bora)).toBeGreaterThan(3)
  await expect.poll(() => frames(page)).toBeGreaterThan(3)
  await expect(page.locator('.tile')).toHaveCount(2)
})

test('a camera that drops out comes back', async ({ page }) => {
  await page.addInitScript(() => {
    const open = navigator.mediaDevices.getUserMedia
    navigator.mediaDevices.getUserMedia = async (wanted) => {
      const stream = await open(wanted)
      ;(window as any).camera = stream.getVideoTracks()[0]
      return stream
    }
  })
  await newRoom(page)
  const preview = page.locator('video')
  await expect(preview).toBeVisible()
  await page.evaluate(() => {
    const { camera } = window as any
    camera.stop()
    camera.dispatchEvent(new Event('ended'))
  })
  const state = () =>
    preview.evaluate(
      (v: HTMLVideoElement) => (v.srcObject as MediaStream).getTracks()[0]!.readyState,
    )
  await expect.poll(state).toBe('live')
  await expect(page.getByRole('button', { name: 'Camera', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
})

test('a wrong link explains itself', async ({ page }) => {
  await page.goto('/r/abc-defg-hij')
  await expect(page.getByRole('heading', { name: 'This meeting does not exist' })).toBeVisible()
  await page.goto('/')
  await page.getByLabel('Have a link or a code?').fill('nonsense')
  await page.getByRole('button', { name: 'Join', exact: true }).click()
  await expect(page.getByText('That is not a meeting link.')).toBeVisible()
})

test('the mini window follows the call above other windows', async ({ browser, page }) => {
  await page.addInitScript(() => {
    // Browsers call this when someone goes to another tab.
    const set = navigator.mediaSession.setActionHandler
    navigator.mediaSession.setActionHandler = function (action, handler) {
      if ((action as string) === 'enterpictureinpicture') (window as any).switchTab = handler
      return set.call(this, action, handler)
    }
  })
  const url = await newRoom(page)
  test.skip(
    !(await page.evaluate(() => 'documentPictureInPicture' in window)),
    'No mini window in this browser',
  )
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  const bora = await person(browser, url, 'Bora', 'en')
  await expect(page.locator('.tile', { hasText: 'Bora' })).toBeVisible()
  expect(await page.evaluate(() => typeof (window as any).switchTab)).toBe('function')

  const opening = page.context().waitForEvent('page')
  await page.getByRole('button', { name: 'Mini window' }).click()
  const mini = await opening
  await expect(mini.locator('.picture > .tile')).toContainText('Bora')
  await expect(mini.locator('.captions.compact')).toContainText('Good morning, shall we start?')
  await mini.getByRole('button', { name: 'Raise hand' }).click()
  await expect(bora.locator('.tile', { hasText: 'Ada' }).getByText('Hand raised')).toBeAttached()
  await mini.getByRole('button', { name: 'Microphone' }).click()
  await expect(page.locator('footer').getByRole('button', { name: 'Microphone' })).toHaveAttribute(
    'aria-pressed',
    'false',
  )
  await bora.getByRole('button', { name: 'React' }).click()
  await bora.locator('.emoji button').nth(5).click()
  await expect(page.locator('.tile', { hasText: 'Bora' }).locator('.reaction svg')).toBeVisible()
  await bora.getByRole('button', { name: 'Leave' }).click()
  await expect(mini.locator('.picture > .tile')).toContainText('You')
})

test('a phone floats whoever speaks as a picture', async ({ browser, page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Firefox floats videos without asking pages')
  const url = await newRoom(page)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  const bora = await phone(browser)
  await bora.goto(url)
  await bora.getByLabel('Your name').fill('Bora')
  await bora.getByRole('button', { name: 'Join now' }).click()
  await expect(bora.locator('.tile', { hasText: 'Ada' }).locator('video')).toBeVisible()
  const toggle = async () => {
    await bora.getByRole('button', { name: 'More' }).click()
    await bora.getByRole('menuitemcheckbox', { name: 'Mini window' }).click()
  }
  const floating = () =>
    bora.evaluate(() => {
      const video = document.pictureInPictureElement as HTMLVideoElement | null
      return video && (video.srcObject as MediaStream).getVideoTracks()[0]!.id
    })
  await toggle()
  await expect.poll(floating).toBeTruthy()

  // Without a camera there is a face to look at, in the same window.
  const camera = page.locator('footer').getByRole('button', { name: 'Camera' })
  for (const on of [false, true]) {
    const before = await floating()
    await camera.click()
    await expect(camera).toHaveAttribute('aria-pressed', String(on))
    await expect.poll(floating).not.toBe(before)
    expect(await floating()).toBeTruthy()
  }

  await toggle()
  await expect.poll(floating).toBeNull()
})

test('offers the mini window where the browser does not open it', async ({ page }) => {
  await host(page)
  test.skip(
    !(await page.evaluate(
      () => 'documentPictureInPicture' in window || !!document.pictureInPictureEnabled,
    )),
    'No mini window in this browser',
  )
  await expect(page.locator('footer')).toBeVisible()
  const look = (hidden: boolean) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, 'hidden', { value: hidden, configurable: true })
      document.dispatchEvent(new Event('visibilitychange'))
    }, hidden)
  await look(true)
  await page.waitForTimeout(1600)
  await look(false)
  await expect(page.getByText('Want to keep an eye on the meeting in other tabs?')).toBeVisible()
})

/** Opens a meeting and goes in as its host. */
async function host(page: Page) {
  const url = await newRoom(page)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  return url
}

test('the first one finds the way in for the others', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 768 })
  await host(page)
  const people = page.getByRole('complementary', { name: 'People' })
  await expect(people.getByText('You are the first one here.')).toBeVisible()
  // Localhost leads nowhere on a phone, so there is nothing to scan.
  await expect(people.getByText('opens on this computer only')).toBeVisible()
  // The own picture leaves room around it.
  const tile = (await page.locator('.tile').boundingBox())!
  expect(tile.width).toBeLessThan(960)
})

test('a recording holds picture and sound, and nobody misses that it runs', async ({
  browser,
  page,
}) => {
  const url = await host(page)
  const guest = await person(browser, url, 'Bora', 'en')
  await expect(page.locator('.tile video.ready')).toHaveCount(2)

  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitem', { name: 'Record the meeting' }).click()
  await expect(guest.getByRole('status').getByText('Ada is recording this meeting')).toBeVisible()
  await expect(guest.locator('header .recording')).toBeVisible()
  await guest.getByRole('button', { name: 'More' }).click()
  await expect(guest.getByRole('menuitem', { name: 'Record the meeting' })).toHaveCount(0)
  await guest.keyboard.press('Escape')
  await expect(page.locator('header .recording time')).toHaveText('00:05', { timeout: 10_000 })

  const saving = page.waitForEvent('download')
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitem', { name: 'Stop and save the recording' }).click()
  const file = await saving
  expect(file.suggestedFilename()).toMatch(/\.(mp4|webm)$/)
  await expect(guest.locator('header .recording')).toHaveCount(0)

  const data = (await readFile(await file.path())).toString('base64')
  const found = await page.evaluate(async (data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    const video = document.createElement('video')
    video.muted = true
    video.src = URL.createObjectURL(new Blob([bytes]))
    await new Promise((ok, no) => ((video.onloadeddata = ok), (video.onerror = no)))
    video.currentTime = 3
    await new Promise((ok) => (video.onseeked = ok))
    const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 })
    const paint = canvas.getContext('2d')!
    paint.drawImage(video, 0, 0)
    // The drawn cameras are colorful, the background is nearly black.
    const vivid = [320, 960].map((x) => {
      const [r, g, b] = paint.getImageData(x, 360, 1, 1).data
      return Math.max(r!, g!, b!) - Math.min(r!, g!, b!)
    })
    const sound = await new AudioContext().decodeAudioData(bytes.buffer)
    const loudest = sound.getChannelData(0).reduce((max, s) => Math.max(max, Math.abs(s)), 0)
    return { width: video.videoWidth, vivid, loudest, length: sound.duration }
  }, data)
  expect(found.width).toBe(1280)
  expect(Math.min(...found.vivid)).toBeGreaterThan(40)
  if (await processesSound(page)) expect(found.loudest).toBeGreaterThan(0.02)
  expect(found.length).toBeGreaterThan(4)
})
