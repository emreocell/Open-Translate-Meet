import { expect, test, visitor, type Browser, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.80' } })

/** Notes whether the page before the meeting ever showed, and lets a test look at the connection. */
const watched = (page: Page) =>
  page.addInitScript(() => {
    const w = window as any
    w.lobby = 0
    new MutationObserver(() => {
      if (document.getElementById('name')) w.lobby++
    }).observe(document, { childList: true, subtree: true })
    w.sockets = []
    w.welcomes = []
    const Real = WebSocket
    window.WebSocket = class extends Real {
      constructor(url: string) {
        super(url)
        w.sockets.push(this)
        this.addEventListener('message', ({ data }) => {
          const message = JSON.parse(data)
          if (message.type === 'welcome') w.welcomes.push(message)
        })
      }
    } as typeof WebSocket
  })

async function room(page: Page, data: object = {}) {
  const { id, hostKey } = await (await page.request.post('/api/rooms', { data })).json()
  return { guest: `/r/${id}`, host: `/r/${id}#host=${encodeURIComponent(hostKey)}` }
}
const inside = (page: Page) => expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
async function join(page: Page, url: string, name: string) {
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: /Join now|Ask to join/ }).click()
}
async function person(browser: Browser, url: string, name: string) {
  const page = await visitor(browser)
  await watched(page)
  await join(page, url, name)
  return page
}
const button = (page: Page, name: string) =>
  page.locator('footer').getByRole('button', { name: new RegExp(`^${name}`) })
const welcome = (page: Page) => page.evaluate(() => (window as any).welcomes.at(-1))
const lobbies = (page: Page) => page.evaluate(() => (window as any).lobby as number)

test('a reload leads straight back to the same seat', async ({ browser, page }) => {
  const url = await room(page, { lobby: true })
  await join(page, url.host, 'Ada')
  await inside(page)
  const bora = await person(browser, url.guest, 'Bora')
  await page.getByRole('button', { name: 'Let in' }).click()
  await inside(bora)
  await button(bora, 'Microphone').click()
  await button(bora, 'Captions').click()
  await button(bora, 'Chat').click()
  await expect(button(page, 'People')).toHaveAccessibleName('People, 2')
  const before = await welcome(bora)
  // While the page lives, there is nothing that a duplicated tab could copy.
  expect(await bora.evaluate(() => sessionStorage.length)).toBe(0)
  const heard: string[] = []
  await page.exposeFunction('heard', (text: string) => heard.push(text))
  await page.evaluate(() =>
    new MutationObserver(() =>
      document.querySelectorAll('.notice').forEach((n) => (window as any).heard(n.textContent)),
    ).observe(document.querySelector('.notices')!, { childList: true, subtree: true }),
  )

  // Held down while the page goes, this key opens the microphone only for that long.
  await bora.keyboard.down('Space')
  await expect(button(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
  await bora.reload()
  await bora.keyboard.up('Space')
  await inside(bora)
  const after = await welcome(bora)
  expect([after.id, after.resume]).toEqual([before.id, before.resume])
  expect(await lobbies(bora)).toBe(0)
  await expect(button(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await expect(button(bora, 'Camera')).toHaveAttribute('aria-pressed', 'true')
  await expect(button(bora, 'Captions')).toHaveAttribute('aria-pressed', 'false')
  await expect(bora.getByRole('complementary', { name: 'Chat' })).toBeVisible()
  expect(await bora.evaluate(() => sessionStorage.length)).toBe(0)
  await expect(button(page, 'People')).toHaveAccessibleName('People, 2')
  await expect(page.locator('.stage .tile', { hasText: 'Bora' })).toHaveCount(1)
  // Neither gone, nor come, nor at the door.
  expect(heard.filter((text) => text.includes('Bora'))).toEqual([])

  // The sound of others arrives again, and everything works a second time.
  await button(bora, 'Microphone').click()
  await bora.reload()
  await inside(bora)
  await expect(button(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.stage .tile', { hasText: 'Bora' }).getByLabel('Muted')).toHaveCount(0)
})

test('a copy of the tab is somebody else, and takes nothing away', async ({ page, context }) => {
  const url = await room(page)
  await watched(page)
  await join(page, url.guest, 'Ada')
  await inside(page)
  // What a duplicated tab would get at the worst moment, when the page is about to load again.
  await page.evaluate(() =>
    addEventListener('pagehide', () => {
      localStorage.setItem('copy', sessionStorage.getItem('otm:seat') ?? '')
    }),
  )
  await page.reload()
  await inside(page)
  const copy = await page.evaluate(() => localStorage.getItem('copy'))
  expect(copy).toContain('resume')

  const twin = await context.newPage()
  await watched(twin)
  await twin.addInitScript((copy) => {
    // A frame of the browser's own may run this, too.
    if (!sessionStorage.getItem('given')) sessionStorage.setItem('otm:seat', copy!)
    sessionStorage.setItem('given', '1')
  }, copy)
  await twin.goto(url.guest)
  await expect(twin.getByLabel('Your name')).toBeVisible()
  expect(await twin.evaluate(() => sessionStorage.getItem('otm:seat'))).toBeNull()
  // Not even a reload of the copy gets the seat.
  await twin.reload()
  await expect(twin.getByLabel('Your name')).toBeVisible()
  await inside(page)
  expect(await page.evaluate(() => (window as any).sockets.length)).toBe(1)

  await twin.getByLabel('Your name').fill('Ada at home')
  await twin.getByRole('button', { name: 'Join now' }).click()
  await inside(twin)
  await expect(button(page, 'People')).toHaveAccessibleName('People, 2')
  // Each comes back as who they were, although both share one browser.
  await page.reload()
  await inside(page)
  await twin.reload()
  await inside(twin)
  for (const [tab, name] of [
    [page, 'Ada'],
    [twin, 'Ada at home'],
  ] as const) {
    const { id, people } = await welcome(tab)
    expect(people).toHaveLength(2)
    expect(people.find((p: any) => p.id === id).name).toBe(name)
  }
})

test('a window opened from the meeting starts at its front door', async ({ page, context }) => {
  const url = await room(page)
  await join(page, url.guest, 'Ada')
  await inside(page)
  const opening = context.waitForEvent('page')
  await page.evaluate(() => void window.open(location.href))
  const other = await opening
  await expect(other.getByLabel('Your name')).toBeVisible()
  await inside(page)
})

test('leaving is for good', async ({ page }) => {
  const url = await room(page)
  await join(page, url.guest, 'Ada')
  await inside(page)
  await page.getByRole('button', { name: 'Leave' }).click()
  await expect(page.getByRole('heading', { name: 'You left' })).toBeVisible()
  await page.reload()
  await expect(page.getByLabel('Your name')).toHaveValue('Ada')
  await expect(page.getByRole('button', { name: 'Leave' })).toHaveCount(0)
})

test('what a host switched off during the reload stays off', async ({ browser, page }) => {
  const url = await room(page)
  await join(page, url.host, 'Ada')
  await inside(page)
  const bora = await person(browser, url.guest, 'Bora')
  await inside(bora)
  await expect(page.locator('.stage .tile', { hasText: 'Bora' }).getByLabel('Muted')).toHaveCount(0)
  // The next page waits until the host is done.
  let go = () => {}
  const done = new Promise<void>((resolve) => (go = resolve))
  await bora.route('**/api/config', async (route) => {
    await done
    await route.continue()
  })
  await bora.reload()
  await expect(bora.getByText('Coming back to the meeting…')).toBeVisible()
  await button(page, 'People').click()
  await page.getByRole('button', { name: 'Mute all guests' }).click()
  go()
  await inside(bora)
  await expect(button(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await expect(button(bora, 'Camera')).toHaveAttribute('aria-pressed', 'true')
})

test('when the seat is gone, the door counts again', async ({ page }) => {
  for (const [data, returns] of [
    [{}, true],
    [{ password: 'sesame' }, false],
  ] as const) {
    const url = await room(page, data)
    await page.goto(url.guest)
    await page.getByLabel('Your name').fill('Ada')
    if (!returns) await page.getByLabel('Password', { exact: true }).fill('sesame')
    await page.getByRole('button', { name: 'Join now' }).click()
    await inside(page)
    // As after half a minute, when nobody knows that seat any more.
    await page.evaluate(() =>
      addEventListener('pagehide', () => {
        const kept = JSON.parse(sessionStorage.getItem('otm:seat')!)
        kept.at -= 30_000
        kept.seat.resume = 'unknown'
        sessionStorage.setItem('otm:seat', JSON.stringify(kept))
      }),
    )
    await page.reload()
    if (returns) await inside(page)
    else {
      await expect(page.getByLabel('Your name')).toHaveValue('Ada')
      await expect(page.getByLabel('Password', { exact: true })).toBeVisible()
    }
  }
})

test('one click gives back what the browser held back', async ({ page }) => {
  await page.addInitScript(() => {
    // As Safari and Chrome do on a page that nobody has touched yet.
    // Looking at a page counts as a touch in these tests, so the browser's own sign says nothing.
    let touched = false
    addEventListener('click', () => (touched = true), { capture: true })
    Object.defineProperty(navigator, 'userActivation', {
      value: {
        get hasBeenActive() {
          return touched
        },
      },
    })
    const open = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices)
    const reloaded =
      (performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming).type ===
      'reload'
    ;(window as any).asked = []
    navigator.mediaDevices.getUserMedia = async (wanted) => {
      ;(window as any).asked.push(Object.keys(wanted ?? {}))
      if (reloaded && !touched) throw new DOMException('', 'NotAllowedError')
      return open(wanted)
    }
  })
  const url = await room(page)
  await join(page, url.guest, 'Ada')
  await inside(page)
  await button(page, 'Microphone').click()
  await page.reload()
  await inside(page)
  const notice = page.locator('.notice', { hasText: 'needs one click' })
  await expect(notice).toHaveCount(1)
  await notice.getByRole('button', { name: 'Turn on' }).click()
  await expect(button(page, 'Camera')).toHaveAttribute('aria-pressed', 'true')
  await expect(notice).toHaveCount(0)
  // The microphone was off before.
  await expect(button(page, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
})
