import WebSocket from 'ws'
import { expect, test, visitor, type Browser, type Page } from './fixtures'

// The server lets one address start only so many meetings, and each file starts several.
test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.20' } })

/** Opens a meeting as its host. */
async function start(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  await join(page, 'Ada')
  return page.url()
}

async function join(page: Page, name: string) {
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.locator('.stage')).toBeVisible()
}

async function guest(browser: Browser, url: string, name: string) {
  const page = await visitor(browser)
  await page.goto(url)
  await join(page, name)
  return page
}

/** Somebody without a browser, which is enough to fill a room. */
async function extra(url: string, name: string, more: object = {}) {
  const { host, pathname } = new URL(url)
  const socket = new WebSocket(`ws://${host}/api/rooms/${pathname.split('/').pop()}/ws`)
  await new Promise((done) => socket.on('open', done))
  const send = (message: object) => socket.send(JSON.stringify(message))
  const welcome = new Promise<any>((done) =>
    socket.on('message', (data) => {
      const message = JSON.parse(String(data))
      if (message.type === 'welcome') done(message)
    }),
  )
  // The server lets go of whoever says nothing.
  const ping = setInterval(() => send({ type: 'ping' }), 5000)
  socket.on('close', () => clearInterval(ping))
  send({ type: 'join', name, lang: 'en', interpret: false, captions: false, ...more })
  return { id: (await welcome).id as number, send, leave: () => socket.close() }
}

/** The host's second hand: a socket with the key that the host's browser keeps. */
async function director(page: Page, url: string) {
  const rooms = await page.evaluate(() => localStorage.getItem('otm:rooms'))
  return extra(url, 'Director', { hostKey: JSON.parse(rooms!)[0].hostKey })
}

const picture = (page: Page, name: string) =>
  page.locator('.stage .cell', { has: page.locator('.name', { hasText: name }) })
const idOf = async (page: Page, name: string) =>
  Number(await picture(page, name).locator('.tile').getAttribute('data-person'))

/** Where a picture ends up once it stands still. */
async function box(page: Page, name: string) {
  await picture(page, name).evaluate((cell) =>
    Promise.all(cell.getAnimations().map((a) => a.finished.catch(() => {}))),
  )
  return (await picture(page, name).boundingBox())!
}
const area = async (page: Page, name: string) => {
  const { width, height } = await box(page, name)
  return width * height
}
const larger = (page: Page, one: string, other: string) =>
  expect
    .poll(async () => (await area(page, one)) > 3 * (await area(page, other)), {
      message: `${one} is much larger than ${other}`,
    })
    .toBe(true)

test('two people swap their pictures with a tap, without a new video', async ({
  browser,
  page,
}) => {
  const url = await start(page)
  const bora = await guest(browser, url, 'Bora')
  await expect(page.locator('.stage video.ready')).toHaveCount(2)
  await larger(page, 'Bora', 'You')
  await page.locator('.stage video').evaluateAll((all) => all.forEach((v) => (v.id = 'same')))

  await picture(page, 'You').click()
  await larger(page, 'You', 'Bora')
  await expect(page.getByText('Large only for you')).toBeVisible()
  await expect(page.locator('.stage video#same')).toHaveCount(2)
  // Nothing changed for the other one.
  await larger(bora, 'Ada', 'You')

  await picture(page, 'You').click({ position: { x: 300, y: 300 } })
  await larger(page, 'Bora', 'You')
  await expect(page.getByText('Large only for you')).toHaveCount(0)

  await test.step('with the keyboard', async () => {
    await page.getByRole('button', { name: 'Make your own picture large' }).focus()
    await page.keyboard.press('Enter')
    await larger(page, 'You', 'Bora')
    await page.getByRole('button', { name: 'Undo' }).click()
    await larger(page, 'Bora', 'You')
    await expect(page.locator('.stage video#same')).toHaveCount(2)
  })
})

test('anybody can be large, and a host puts somebody in front for all', async ({
  browser,
  page,
}) => {
  const url = await start(page)
  const bora = await guest(browser, url, 'Bora')
  await extra(url, 'Cem')
  await expect(picture(page, 'Cem')).toBeVisible()

  await picture(page, 'You').click()
  await larger(page, 'You', 'Bora')
  await picture(page, 'Cem').click()
  await larger(page, 'Cem', 'You')

  await test.step('two pictures one right after the other are no double tap', async () => {
    const cells = await Promise.all(['You', 'Bora'].map((n) => picture(page, n).elementHandle()))
    await page.evaluate((all) => all.forEach((cell) => (cell as HTMLElement).click()), cells)
    await larger(page, 'Bora', 'Cem')
    await picture(page, 'Cem').click()
    await larger(page, 'Cem', 'You')
  })

  const host = await director(page, url)
  const boraId = await idOf(page, 'Bora')
  host.send({ type: 'spotlight', at: { id: boraId, screen: false } })
  await test.step('a new spotlight wins over an older choice', async () => {
    await larger(page, 'Bora', 'Cem')
    await larger(bora, 'You', 'Cem')
    await expect(page.getByText('Bora is in front for everyone')).toBeVisible()
    await expect(bora.getByText('You are in front for everyone')).toBeVisible()
    await expect(picture(page, 'Bora').getByText('In front for everyone')).toBeVisible()
  })
  await test.step('a choice made after it wins on this device', async () => {
    await picture(page, 'Cem').click()
    await larger(page, 'Cem', 'Bora')
    await larger(bora, 'You', 'Cem')
    await page.getByRole('button', { name: 'Back to what the host shows' }).click()
    await larger(page, 'Bora', 'Cem')
  })
  await test.step('it ends when the person leaves', async () => {
    await bora.getByRole('button', { name: 'Leave' }).click()
    await expect(page.locator('.focus')).toHaveCount(0)
  })
})

test('the choice of a view stays, and all people fit into it', async ({ page }) => {
  const url = await start(page)
  await Promise.all(Array.from({ length: 15 }, (_, i) => extra(url, `Guest ${i + 1}`)))
  await expect(page.getByRole('button', { name: 'People, 16' })).toBeVisible()
  await page.locator('body').press('v')
  const dialog = page.getByRole('dialog', { name: 'Layout' })
  await dialog.getByText('Speaker', { exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(page.locator('.focus')).toHaveCount(1)
  await expect(page.getByRole('button', { name: 'Next page' })).toBeEnabled()

  for (const [width, height] of [
    [1440, 900],
    [768, 1024],
    [375, 720],
    [812, 375],
  ] as const) {
    await page.setViewportSize({ width, height })
    await expect(async () => {
      const stage = (await page.locator('.stage').boundingBox())!
      for (const cell of await page.locator('.stage .cell').all()) {
        const { x, y, width, height } = (await cell.boundingBox())!
        expect(x).toBeGreaterThanOrEqual(stage.x - 1)
        expect(y).toBeGreaterThanOrEqual(stage.y - 1)
        expect(x + width).toBeLessThanOrEqual(stage.x + stage.width + 1)
        expect(y + height).toBeLessThanOrEqual(stage.y + stage.height + 1)
      }
    }).toPass()
  }

  await page.reload()
  await join(page, 'Ada')
  await expect(page.locator('.focus')).toHaveCount(1)
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Layout' }).click()
  await dialog.getByText('Grid', { exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(page.locator('.focus')).toHaveCount(0)
})

test('the own picture can be hidden, moved to a corner and shown again', async ({ page }) => {
  const url = await start(page)
  await extra(url, 'Bora')
  const stage = () => page.locator('.stage').boundingBox()
  const drag = async (to: 'left' | 'right') => {
    const from = await box(page, 'You')
    const all = (await stage())!
    await page.mouse.move(from.x + 40, from.y + 60)
    await page.mouse.down()
    await page.mouse.move(all.x + all.width / 2, all.y + all.height / 2, { steps: 4 })
    await page.mouse.move(all.x + (to === 'left' ? 90 : all.width - 90), all.y + all.height - 90, {
      steps: 4,
    })
    await page.mouse.up()
  }
  const place = async () => {
    const [own, all] = [await box(page, 'You'), (await stage())!]
    const bottom = own.y + own.height / 2 > all.y + all.height / 2
    const right = own.x + own.width / 2 > all.x + all.width / 2
    return `${bottom ? 'bottom' : 'top'} ${right ? 'right' : 'left'}`
  }
  await expect.poll(place).toBe('top right')
  await drag('left')
  await expect.poll(place).toBe('bottom left')
  // Letting go is not a tap.
  await larger(page, 'Bora', 'You')

  await page.getByRole('button', { name: 'Make your own picture large' }).focus()
  await page.keyboard.press('ArrowRight')
  await expect.poll(place).toBe('bottom right')

  await page.reload()
  await join(page, 'Ada')
  // The seat from before the reload stays free for a while.
  await expect.poll(place, { timeout: 40_000 }).toBe('bottom right')

  await picture(page, 'You').hover()
  await page.getByRole('button', { name: 'Hide my picture' }).click()
  await expect(picture(page, 'You')).toHaveCount(0)
  await page.getByRole('button', { name: 'Your camera is on' }).click()
  await expect(picture(page, 'You')).toBeVisible()
})

test('a large picture fills the window until Escape', async ({ page }) => {
  const url = await start(page)
  await extra(url, 'Bora')
  await expect(picture(page, 'Bora')).toBeVisible()
  await picture(page, 'Bora').dblclick({ position: { x: 200, y: 200 } })
  await expect(page.getByRole('button', { name: 'Leave full screen' })).toBeAttached()
  await expect(page.locator('footer')).toBeHidden()
  await larger(page, 'Bora', 'You')
  await page.keyboard.press('Escape')
  await expect(page.locator('footer')).toBeVisible()
})

test('nobody sends a picture that is not on screen', async ({ browser, page }) => {
  const url = await start(page)
  const wants: Record<string, string>[] = []
  const bora = await visitor(browser)
  bora.on('websocket', (socket) =>
    socket.on('framesent', ({ payload }) => {
      const message = JSON.parse(String(payload))
      if (message.type === 'view') wants.push(Object.fromEntries(message.want))
    }),
  )
  await bora.setViewportSize({ width: 390, height: 664 })
  await bora.goto(url)
  await join(bora, 'Bora')
  const ada = await idOf(bora, 'Ada')
  await expect.poll(() => wants.at(-1)?.[ada]).toBe('high')
  const others = []
  for (let i = 1; i <= 8; i++) others.push(await extra(url, `Guest ${i}`))
  const last = others.at(-1)!.id
  await expect.poll(() => wants.at(-1)?.[last]).toBe('off')
  await expect.poll(() => wants.at(-1)?.[ada]).toBe('low')
})
