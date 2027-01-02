import { expect, processesSound, phone, test, visitor, type Browser, type Page } from './fixtures'

// The server lets one address start only so many meetings, and each file starts several.
test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.30' } })

/** Opens a meeting and goes in as its host. */
async function host(page: Page, name = 'Ada') {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  await enter(page, name)
  return page.url()
}

async function enter(page: Page, name: string) {
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
}

async function guest(browser: Browser, url: string, name: string) {
  const page = await visitor(browser)
  await page.goto(url)
  await enter(page, name)
  return page
}

/** The color in the middle of a video: blue for the front camera, orange for the back. */
const color = (page: Page, video: string) =>
  page
    .locator(video)
    .first()
    .evaluate((v: HTMLVideoElement) => {
      const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 })
      const paint = canvas.getContext('2d')!
      paint.drawImage(v, v.videoWidth / 2, v.videoHeight / 2, 1, 1, 0, 0, 1, 1)
      const [r, , b] = paint.getImageData(0, 0, 1, 1).data
      return b! > r! + 40 ? 'blue' : r! > b! + 40 ? 'orange' : 'neither'
    })

const mic = (page: Page) => page.locator('footer').getByRole('button', { name: 'Microphone' })
const muted = (page: Page, name: string) =>
  page.locator('.tile', { hasText: name }).getByLabel('Muted')

test('a phone shows what is in front of it, before and in the meeting', async ({
  browser,
  page,
}) => {
  const url = await host(page)
  const bora = await phone(browser)
  await bora.goto(url)
  await expect.poll(() => color(bora, '.picture video')).toBe('blue')
  await expect(bora.locator('.picture video')).toHaveCSS('scale', '-1 1')

  await test.step('before the meeting', async () => {
    await bora.getByRole('button', { name: 'Use the back camera' }).tap()
    await expect.poll(() => color(bora, '.picture video')).toBe('orange')
    await expect(bora.locator('.picture video')).toHaveCSS('scale', 'none')
    await bora.getByRole('button', { name: 'Use the front camera' }).tap()
    await expect.poll(() => color(bora, '.picture video')).toBe('blue')
  })

  await enter(bora, 'Bora')
  const seen = '.tile:not(.mine) video.ready'
  await expect.poll(() => color(page, seen)).toBe('blue')

  await test.step('in the meeting, over the same connection', async () => {
    await bora.locator('footer').getByRole('button', { name: 'Use the back camera' }).tap()
    await expect.poll(() => color(page, seen)).toBe('orange')
    expect(await bora.evaluate(() => (window as any).connections.length)).toBe(1)
  })

  await test.step('two quick taps are one', async () => {
    const before = await bora.evaluate(() => (window as any).phone.asked)
    await bora
      .locator('footer')
      .getByRole('button', { name: 'Use the front camera' })
      .evaluate((b) => {
        ;(b as HTMLElement).click()
        ;(b as HTMLElement).click()
      })
    await expect.poll(() => color(page, seen)).toBe('blue')
    expect(await bora.evaluate(() => (window as any).phone.asked)).toBe(before + 1)
  })
})

test('a back camera that does not open leaves the front one on, and says so', async ({
  browser,
  page,
}) => {
  const url = await host(page)
  const bora = await phone(browser, { broken: true })
  await bora.goto(url)
  await enter(bora, 'Bora')
  await bora.locator('footer').getByRole('button', { name: 'Use the back camera' }).tap()
  await expect(bora.getByText('The back camera did not open.')).toBeVisible()
  await expect(bora.getByRole('button', { name: 'Camera', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
  await expect.poll(() => color(page, '.tile:not(.mine) video.ready')).toBe('blue')
})

test('everything on a phone is large enough for a finger', async ({ browser, page }) => {
  test.slow()
  const url = await host(page)
  const targets = async (who: Page, scope: string) =>
    who.locator(`${scope} :is(button, label.switch):visible`).evaluateAll((all) =>
      all
        .map((e) => ({ name: e.getAttribute('aria-label') ?? e.textContent!.trim(), box: e }))
        .map(({ name, box }) => ({ name, ...box.getBoundingClientRect().toJSON() }))
        .filter((b) => b.width < 43.9 || b.height < 43.9 || b.right > innerWidth || b.left < 0)
        .map((b) => `${b.name}: ${Math.round(b.width)} × ${Math.round(b.height)}`),
    )
  for (const [width, height] of [
    [360, 740],
    [375, 667],
    [430, 932],
    [740, 360],
    [844, 390],
  ] as const) {
    const bora = await phone(browser, { width, height })
    // Growing menus are smaller than they will be.
    await bora.emulateMedia({ reducedMotion: 'reduce' })
    await bora.goto(url)
    await enter(bora, `Bora ${width}`)
    expect(await targets(bora, 'footer'), `footer at ${width}`).toEqual([])
    await bora.getByRole('button', { name: 'More' }).tap()
    const menu = bora.getByRole('menu', { name: 'More' })
    await expect(menu).toBeInViewport({ ratio: 1 })
    expect(await targets(bora, '[role="menu"]:popover-open'), `menu at ${width}`).toEqual([])
    await expect(menu.getByRole('menuitem', { name: 'Keyboard shortcuts' })).toHaveCount(0)
    await menu.getByRole('menuitem', { name: 'Camera and sound' }).tap()
    expect(await targets(bora, 'dialog[open]'), `dialog at ${width}`).toEqual([])
    await bora.context().close()
  }
})

test('noise suppression is a choice, and stays one', async ({ page, browserName }) => {
  await host(page)
  const settings = () =>
    page.evaluate((firefox) => {
      const [connection] = (window as any).connections as RTCPeerConnection[]
      const track = connection!.getSenders().find((s) => s.track?.kind === 'audio')?.track
      // The fake microphone of Firefox cannot filter, so there it counts what the app asked for.
      const from = firefox ? track?.getConstraints() : track?.getSettings()
      return { on: from?.noiseSuppression, state: track?.readyState }
    }, browserName === 'firefox')
  await expect.poll(settings).toEqual({ on: true, state: 'live' })
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitem', { name: 'Camera and sound' }).click()
  const choice = page.getByRole('switch', { name: /Filter out noise/ })
  await expect(choice).toBeChecked()
  await choice.click()
  await expect.poll(settings).toEqual({ on: false, state: 'live' })
  // The connection explains itself a few seconds later.
  await expect(page.getByRole('dialog').getByText('Delay')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: 'Camera and sound' }).click()
  await expect(page.getByRole('switch', { name: /Filter out noise/ })).not.toBeChecked()
})

test('the space bar talks for as long as it is down', async ({ browser, page }) => {
  const url = await host(page)
  const bora = await guest(browser, url, 'Bora')
  await mic(page).click()
  await expect(muted(bora, 'Ada')).toBeVisible()
  // The button still has the focus from the click. That must not press it.
  await page.keyboard.down('Space')
  await expect(mic(page)).toHaveAttribute('aria-pressed', 'true')
  await expect(muted(bora, 'Ada')).toHaveCount(0)
  await page.keyboard.down('Space')
  await page.keyboard.up('Space')
  await expect(mic(page)).toHaveAttribute('aria-pressed', 'false')
  await expect(muted(bora, 'Ada')).toBeVisible()

  await test.step('but writes a space in a message', async () => {
    await page.getByRole('button', { name: /^Chat/ }).click()
    await page.getByLabel('Write a message').fill('a')
    await page.keyboard.press('End')
    await page.keyboard.down('Space')
    await expect(mic(page)).toHaveAttribute('aria-pressed', 'false')
    await page.keyboard.up('Space')
    await expect(page.getByLabel('Write a message')).toHaveValue('a ')
  })
})

test('somebody who talks while muted is told so', async ({ browser, page }) => {
  // A steady voice instead of the short beeps of the browser's own fake microphone
  await page.addInitScript(() => {
    const open = navigator.mediaDevices.getUserMedia
    navigator.mediaDevices.getUserMedia = async (wanted) => {
      const stream = await open(wanted)
      const old = stream.getAudioTracks()[0]
      if (!old) return stream
      const context = new AudioContext()
      const out = context.createMediaStreamDestination()
      const tone = context.createOscillator()
      tone.connect(out)
      tone.start()
      stream.removeTrack(old)
      stream.addTrack(out.stream.getAudioTracks()[0]!)
      return stream
    }
  })
  const url = await host(page)
  test.skip(!(await processesSound(page)), 'No sound output')
  await guest(browser, url, 'Bora')
  await mic(page).click()
  const hint = page.getByText('You are talking, but your microphone is off.')
  await expect(hint).toBeVisible()
  await page.getByRole('button', { name: 'Turn on' }).click()
  await expect(mic(page)).toHaveAttribute('aria-pressed', 'true')
  await expect(hint).toHaveCount(0)
  // Once is enough for a while.
  await mic(page).click()
  await page.waitForTimeout(2500)
  await expect(hint).toHaveCount(0)
})

test('the shortcuts are listed and work', async ({ page }) => {
  await host(page)
  await page.keyboard.press('Shift+?')
  const list = page.getByRole('dialog', { name: 'Keyboard shortcuts' })
  await expect(list).toBeVisible()
  await expect(list.locator('kbd', { hasText: 'Space' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(list).toBeHidden()
  await page.keyboard.press('Alt+c')
  await expect(page.getByLabel('Write a message')).toBeVisible()
  await page.getByLabel('Write a message').click()
  await page.keyboard.type('really?')
  await expect(list).toBeHidden()
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitem', { name: 'Keyboard shortcuts' }).click()
  await expect(list).toBeVisible()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Alt+h')
  await expect(page.locator('footer').getByRole('button', { name: 'Raise hand' })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
})

test('keyboard focus follows the side panel and returns to its button', async ({ page }) => {
  await host(page)
  const chat = page.getByRole('button', { name: 'Chat', exact: true })
  const transcript = page.getByRole('button', { name: 'Transcript', exact: true })
  const close = page.getByRole('complementary').getByRole('button', { name: 'Close' })

  await chat.focus()
  await page.keyboard.press('Enter')
  await expect(close).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(page.getByLabel('Write a message')).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await page.keyboard.press('Enter')
  await expect(chat).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(transcript).toBeFocused()

  await page.setViewportSize({ width: 390, height: 720 })
  await page.keyboard.press('Space')
  await expect(close).toBeFocused()
  await expect(page.locator('footer')).toHaveJSProperty('inert', true)
  await page.keyboard.press('Alt+p')
  await expect(page.getByRole('complementary', { name: 'People' })).toBeVisible()
  await expect(close).toBeFocused()
  await page.keyboard.press('Space')
  await expect(page.getByRole('button', { name: /^People,/ })).toBeFocused()
})

test('the title counts what waits', async ({ browser, page }) => {
  const url = await host(page)
  const bora = await guest(browser, url, 'Bora')
  await bora.getByRole('button', { name: 'Chat', exact: true }).click()
  for (const text of ['One', 'Two']) {
    await bora.getByLabel('Write a message').fill(text)
    await bora.keyboard.press('Enter')
  }
  await expect(page).toHaveTitle(/^\(2\) /)
  await expect(page.getByRole('button', { name: 'Chat, 2 new messages' })).toBeVisible()
  await page.getByRole('button', { name: /^Chat/ }).click()
  await expect(page).not.toHaveTitle(/^\(/)
  await expect(bora).not.toHaveTitle(/^\(/)
})

test('saving data leaves out the large picture and keeps the call alive', async ({
  browser,
  page,
}) => {
  test.slow()
  const url = await host(page)
  const bora = await guest(browser, url, 'Bora')
  await expect(bora.locator('.tile:not(.mine) video.ready')).toBeVisible()
  /** Pictures sent per layer within a second */
  const sent = () =>
    page.evaluate(async () => {
      const count = async () => {
        const [connection] = (window as any).connections as RTCPeerConnection[]
        const stats = [...(await connection!.getStats()).values()]
        const video = stats.filter((s) => s.type === 'outbound-rtp' && s.kind === 'video' && s.rid)
        return Object.fromEntries(video.map((s) => [s.rid, s.framesSent ?? 0]))
      }
      const before = await count()
      await new Promise((resolve) => setTimeout(resolve, 1000))
      const after = await count()
      return Object.keys(after)
        .filter((rid) => after[rid] - (before[rid] ?? 0) > 2)
        .sort()
        .join()
    })
  // The full picture only comes once the browser trusts the connection.
  await expect.poll(sent, { timeout: 30_000 }).toBe('f,h,q')
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Save data' }).click()
  await expect(page.getByText('Pictures are smaller now.')).toBeVisible()
  await expect.poll(sent).toBe('h,q')
  const time = () =>
    bora.locator('.tile:not(.mine) video').evaluate((v: HTMLVideoElement) => v.currentTime)
  const before = await time()
  await expect.poll(time).toBeGreaterThan(before + 1)
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Save data' }).click()
  await expect.poll(sent, { timeout: 30_000 }).toContain('q')
  const all = () =>
    page.evaluate(() => {
      const [connection] = (window as any).connections as RTCPeerConnection[]
      const senders = connection!.getSenders().map((s) => s.getParameters().encodings)
      return senders.find((e) => e.length === 3)?.every((e) => e.active)
    })
  await expect.poll(all).toBe(true)
})

test('a weak connection is noticed by its owner and by the others', async ({ browser, page }) => {
  test.slow()
  const url = await host(page)
  const bora = await phone(browser)
  await bora.addInitScript(() => {
    // Everything takes more than a second to arrive.
    const real = RTCPeerConnection.prototype.getStats
    RTCPeerConnection.prototype.getStats = async function () {
      const slow = (s: any) => (s.type === 'candidate-pair' ? { currentRoundTripTime: 1.2 } : {})
      const report = await real.call(this)
      return new Map([...report].map(([id, s]) => [id, { ...s, ...slow(s) }])) as any
    }
  })
  const heard: string[] = []
  page.on('websocket', (socket) => {
    socket.on('framereceived', ({ payload }) => {
      const message = JSON.parse(String(payload))
      if (message.type === 'person' && message.name === 'Bora') heard.push(String(message.weak))
    })
  })
  // Listening starts with a new socket.
  await page.reload()
  await enter(page, 'Ada')
  await bora.goto(url)
  await enter(bora, 'Bora')
  await expect(bora.getByText('Your connection is weak.')).toBeVisible({ timeout: 40_000 })
  await expect.poll(() => heard.at(-1)).toBe('true')
  await bora.getByRole('button', { name: 'Save data' }).tap()
  await expect(bora.getByText('Your connection is weak.')).toHaveCount(0)
  await expect(bora.getByText('Pictures are smaller now.')).toBeVisible()
  expect(heard.filter((w, i) => w !== heard[i - 1])).toEqual(['false', 'true'])
})
