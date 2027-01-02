import { expect, test, visitor, type Browser, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.70' } })

/** Lets a test cut the line, hold new ones back, and read what was sent. */
const tapped = (page: Page) =>
  page.addInitScript(() => {
    const Real = WebSocket
    const all: WebSocket[] = ((window as any).sockets = [])
    const sent: any[] = ((window as any).sent = [])
    window.WebSocket = class extends Real {
      constructor(url: string) {
        super((window as any).offline ? url.replace('/api/', '/nowhere/') : url)
        all.push(this)
      }
      override send(data: string) {
        sent.push(JSON.parse(data))
        super.send(data)
      }
    } as typeof WebSocket
  })
const cut = (page: Page) =>
  page.evaluate(() => {
    ;(window as any).offline = true
    ;(window as any).sockets.at(-1).close()
  })
const mend = (page: Page) => page.evaluate(() => ((window as any).offline = false))
/** What the server would say */
const hears = (page: Page, message: object) =>
  page.evaluate((message) => {
    const data = JSON.stringify(message)
    ;(window as any).sockets.at(-1).onmessage(new MessageEvent('message', { data }))
  }, message)

async function room(page: Page, data: object = {}): Promise<{ id: string; url: string }> {
  const { id, hostKey } = await (await page.request.post('/api/rooms', { data })).json()
  return { id, url: `/r/${id}#host=${encodeURIComponent(hostKey)}` }
}
async function join(page: Page, url: string, name: string) {
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
}
async function guest(browser: Browser, id: string, name: string) {
  const page = await visitor(browser)
  await tapped(page)
  await join(page, `/r/${id}`, name)
  return page
}
const button = (page: Page, name: string) =>
  page.locator('footer').getByRole('button', { name: new RegExp(`^${name}`) })
const line = (id: number, over: object = {}) => ({
  type: 'line',
  id,
  speaker: 99,
  name: 'Bora',
  at: Date.now(),
  until: Date.now(),
  text: `Sentence number ${id}`,
  lang: 'en',
  translations: {},
  done: true,
  ...over,
})

test('a message written without a connection waits in its box', async ({ browser, page }) => {
  await tapped(page)
  const { id, url } = await room(page)
  await join(page, url, 'Ada')
  const bora = await guest(browser, id, 'Bora')
  await button(bora, 'Chat').click()
  await button(page, 'Chat').click()
  await cut(page)
  const box = page.getByLabel('Write a message')
  await box.fill('Main Street 5')
  await box.press('Enter')
  await expect(box).toHaveValue('Main Street 5')
  await expect(page.getByRole('alert').filter({ hasText: 'Not sent' })).toBeVisible()
  await mend(page)
  await expect(page.getByText('Not sent')).toHaveCount(0)
  await box.press('Enter')
  await expect(box).toHaveValue('')
  await expect(bora.getByRole('log').getByText('Main Street 5')).toBeVisible()
})

test('the Enter that confirms a word sends nothing', async ({ page }) => {
  await join(page, (await room(page)).url, 'Ada')
  await button(page, 'Chat').click()
  const box = page.getByLabel('Write a message')
  await box.fill('会議')
  // Safari says that the writing is over before it reports this key.
  await box.evaluate((field) =>
    field.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true } as any),
    ),
  )
  await expect(box).toHaveValue('会議')
  await box.press('Enter')
  await expect(box).toHaveValue('')
})

test('a password set in the last moment is asked for', async ({ browser, page }) => {
  await tapped(page)
  const { id, url } = await room(page)
  await join(page, url, 'Ada')
  const bora = await visitor(browser)
  await bora.goto(`/r/${id}`)
  await bora.getByLabel('Your name').fill('Bora')
  const send = (message: object) =>
    page.evaluate((m) => (window as any).sockets.at(-1).send(JSON.stringify(m)), message)
  await send({ type: 'password', password: 'sesame' })
  await bora.getByRole('button', { name: 'Join now' }).click()
  const field = bora.getByLabel('Password', { exact: true })
  await expect(field).toBeFocused()
  await expect(bora.getByRole('alert')).toHaveText(/has a password now/)
  await field.fill('wrong')
  await bora.getByRole('button', { name: 'Join now' }).click()
  await expect(bora.getByRole('alert')).toHaveText(/not right/)
  // And taken away again, the page does not insist on it.
  await send({ type: 'password', password: null })
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
  await field.fill('')
  const inside = bora.getByRole('button', { name: 'Leave' })
  await expect(async () => {
    // On a busy computer the last try may still be on its way in.
    if (!(await inside.isVisible())) {
      await bora.getByRole('button', { name: 'Join now' }).click({ timeout: 1000 })
    }
    await expect(inside).toBeVisible({ timeout: 1000 })
  }).toPass()
})

test('notices stay above the small picture', async ({ browser, page }) => {
  await tapped(page)
  const { id, url } = await room(page)
  await join(page, url, 'Ada')
  await guest(browser, id, 'Bora')
  await expect(page.locator('.corner')).toBeVisible()
  for (const at of ['topStart', 'topEnd']) {
    await page.evaluate((corner) => {
      const key = 'otm:settings'
      localStorage.setItem(key, JSON.stringify({ ...JSON.parse(localStorage[key]), corner }))
    }, at)
    for (const width of [1280, 1000]) {
      await page.setViewportSize({ width, height: 720 })
      await hears(page, {
        type: 'asked',
        what: 'screen',
        by: 'Somebody with a very long name that makes this notice as wide as it can be at all, really',
      })
      const notice = page.locator('.passing .notice').last()
      await expect(notice).toBeVisible()
      const covered = await notice.evaluate((el) => {
        const { left, right, top, bottom } = el.getBoundingClientRect()
        const points = [left + 20, (left + right) / 2, right - 20]
        return points.filter((x) => !el.contains(document.elementFromPoint(x, (top + bottom) / 2)))
          .length
      })
      expect(covered).toBe(0)
    }
  }
  const order = await page.evaluate(() =>
    ['.notices', '.corner'].map((s) => Number(getComputedStyle(document.querySelector(s)!).zIndex)),
  )
  expect(order[0]).toBeGreaterThan(order[1]!)
})

test('notes open where they can be read, and the transcript goes on', async ({ page }) => {
  await tapped(page)
  await join(page, (await room(page)).url, 'Ada')
  for (let n = 1; n <= 40; n++) await hears(page, line(n))
  await button(page, 'Transcript').click()
  const panel = page.getByRole('complementary', { name: 'Transcript' })
  await expect(panel.getByText('Sentence number 40')).toBeInViewport()
  await expect(panel.getByRole('radio')).toHaveCount(0)
  const write = panel.getByRole('button', { name: 'Write notes' })
  // Nobody asks the server, as its notes could come later than these and open once more.
  await page.evaluate(() => {
    const socket = (window as any).sockets.at(-1)
    const send = socket.send.bind(socket)
    socket.send = (data: unknown) => JSON.parse(String(data)).type === 'notes' || send(data)
  })
  await write.focus()
  await page.keyboard.press('Enter')
  await expect(panel.getByRole('button', { name: 'Writing notes' })).toBeVisible()
  await hears(page, { type: 'notes', text: '# Decisions\n- Ship on Monday', error: null })
  const notes = panel.getByRole('region', { name: 'Notes' })
  await expect(notes.getByRole('heading', { name: 'Decisions' })).toBeInViewport()
  await expect(notes).toBeFocused()
  await expect(panel.getByRole('status')).toHaveText('The notes are ready.')
  await panel.getByText('Transcript', { exact: true }).last().click()
  await expect(panel.getByText('Sentence number 40')).toBeInViewport()
  await hears(page, line(41))
  await expect(panel.getByText('Sentence number 41')).toBeInViewport()
  await expect(panel.getByRole('radio', { name: 'Transcript' })).toBeChecked()

  // With the panel closed, a notice leads there.
  await panel.getByRole('button', { name: 'Close' }).click()
  await hears(page, { type: 'notes', text: 'Second version', error: null })
  const notice = page.locator('.notice', { hasText: 'The notes are ready.' })
  await notice.getByRole('button', { name: 'Open' }).click()
  await expect(panel.getByText('Second version')).toBeVisible()
})

test('a time stays apart from a Latin name in Arabic', async ({ page }) => {
  await tapped(page)
  await page.addInitScript(() =>
    localStorage.setItem('otm:settings', JSON.stringify({ name: 'Ada', lang: 'ar', ui: 'ar' })),
  )
  await page.goto((await room(page)).url)
  await page.locator('button.go').click()
  await expect(page.locator('footer .leave')).toBeVisible()
  await hears(page, line(1))
  await hears(page, { type: 'chat', ...chatLine })
  /** How far the time sits behind the name, which ends on its left */
  const gap = (where: string) =>
    page.locator(`${where} .who`, { hasText: 'Bora' }).evaluate((who) => {
      const name = document.createRange()
      name.selectNode(who.firstChild!)
      const time = who.querySelector('time')!.getBoundingClientRect()
      return name.getBoundingClientRect().left - time.right
    })
  await page.locator('footer .end button').last().click()
  expect(await gap('.lines')).toBeGreaterThan(4)
  await page.locator('footer .end button').nth(1).click()
  expect(await gap('.messages')).toBeGreaterThan(4)
})
const chatLine = {
  id: 2,
  from: 99,
  name: 'Bora',
  at: Date.now(),
  text: 'Hi',
  lang: 'en',
  translations: {},
}

test('a page that the browser kept aside takes its seat again', async ({ browser, page }) => {
  await tapped(page)
  const { id, url } = await room(page)
  await join(page, url, 'Ada')
  const bora = await guest(browser, id, 'Bora')
  const leave = (kind: string) =>
    bora.evaluate((kind) => dispatchEvent(new PageTransitionEvent(kind, { persisted: true })), kind)
  await leave('pagehide')
  expect(await bora.evaluate(() => (window as any).sent)).toContainEqual({ type: 'away' })
  await leave('pageshow')
  await expect.poll(() => bora.evaluate(() => (window as any).sockets.length)).toBe(2)
  await expect(bora.getByText('Reconnecting…')).toHaveCount(0)
  await expect(button(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
  await expect(button(page, 'People')).toHaveAccessibleName('People, 2')
  await expect(page.getByText('Bora left')).toHaveCount(0)
})
