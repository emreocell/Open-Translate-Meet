import AxeBuilder from '@axe-core/playwright'
import { expect, test, visitor, type Browser, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.10' } })

async function join(page: Page, url: string, name: string) {
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: /Join now|Ask to join/ }).click()
}

async function person(browser: Browser, url: string, name: string) {
  const page = await visitor(browser)
  await join(page, url, name)
  return page
}

/** Ada starts the meeting. Returns its link, without the host key. */
async function start(page: Page, options: { lobby?: boolean } = {}) {
  await page.goto('/')
  if (options.lobby) {
    await page.getByRole('button', { name: 'Options' }).click()
    await page.getByLabel('Approve each guest').check()
    await page.keyboard.press('Escape')
  }
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByText('You are the first one here.')).toBeVisible()
  return page.url()
}

const tile = (page: Page, name: string) => page.locator('.stage .tile', { hasText: name })
const footer = (page: Page, name: string) =>
  page.locator('footer').getByRole('button', { name, exact: true })
const people = async (page: Page) => {
  // The panel that greets the first person closes by itself when the second one comes.
  await expect(page.getByRole('button', { name: /^People, [2-9]/ })).toBeVisible()
  await page.getByRole('button', { name: /^People/ }).click()
  return page.getByRole('complementary')
}
const act = async (page: Page, name: string, action: string | RegExp) => {
  await page
    .getByRole('complementary')
    .getByRole('button', { name: `Actions for ${name}` })
    .click()
  await page.getByRole('menuitem', { name: action }).click()
}
const notice = (page: Page, text: string) => page.locator('.notice', { hasText: text })

/** What a browser sent, to look at messages that change nothing on this page. */
const tapped = (page: Page) =>
  page.addInitScript(() => {
    const sent: string[] = ((window as any).sent = [])
    const send = WebSocket.prototype.send
    WebSocket.prototype.send = function (data) {
      if (typeof data === 'string') sent.push(data)
      send.call(this, data as string)
    }
  })

/** Video frames decoded in one second. */
const frames = (page: Page) =>
  page.evaluate(async () => {
    const decoded = async () => {
      const stats = await (window as any).connections.at(-1).getStats()
      return [...stats.values()].reduce((sum: number, s: any) => sum + (s.framesDecoded ?? 0), 0)
    }
    const before = await decoded()
    await new Promise((resolve) => setTimeout(resolve, 1000))
    return (await decoded()) - before
  })

async function accessible(page: Page, part = 'html') {
  // While a window still fades in, its colours are not the ones people read.
  await page.evaluate(() =>
    Promise.allSettled(
      document
        .getAnimations()
        .filter(
          (a) => a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity,
        )
        .map((a) => a.finished),
    ),
  )
  const { violations } = await new AxeBuilder({ page })
    .include(part)
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze()
  expect(violations.map((v) => [v.id, v.nodes.map((n) => n.html.slice(0, 160))])).toEqual([])
}

test('a host mutes, turns off a camera and asks for both again', async ({ browser, page }) => {
  await tapped(page)
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  await expect(tile(page, 'Bora')).toBeVisible()
  await people(page)

  await act(page, 'Bora', 'Mute')
  await expect(notice(page, 'Muted Bora')).toBeVisible()
  await expect(notice(bora, 'Ada muted you')).toBeVisible()
  await expect(footer(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await expect(tile(page, 'Bora').getByLabel('Muted')).toBeVisible()

  await act(page, 'Bora', 'Turn off camera')
  await expect(notice(bora, 'Ada turned off your camera')).toBeVisible()
  await expect(footer(bora, 'Camera')).toHaveAttribute('aria-pressed', 'false')

  await test.step('nobody can be turned on from afar, only asked', async () => {
    await act(page, 'Bora', 'Ask to unmute')
    const asked = notice(bora, 'Ada asks you to turn on your microphone')
    await expect(asked).toBeVisible()
    await expect(footer(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
    await asked.getByRole('button', { name: 'Turn on' }).click()
    await expect(footer(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
    await expect(asked).toHaveCount(0)

    await act(page, 'Bora', 'Ask to turn on camera')
    const camera = notice(bora, 'Ada asks you to turn on your camera')
    await camera.getByRole('button', { name: 'Not now' }).click()
    await expect(camera).toHaveCount(0)
    await expect(footer(bora, 'Camera')).toHaveAttribute('aria-pressed', 'false')
  })

  await test.step('everyone gets the same picture in front', async () => {
    await act(page, 'Bora', 'Put in front for everyone')
    const sent = await page.evaluate(() => (window as any).sent.map((s: string) => JSON.parse(s)))
    expect(sent.find((m: any) => m.type === 'spotlight')?.at).toMatchObject({ screen: false })
    await act(page, 'Bora', 'Take from the front')
    await expect(notice(page, 'Nobody is in front any more')).toBeVisible()
  })

  await test.step('guests have no such menu, only what concerns themselves', async () => {
    const panel = await people(bora)
    await expect(panel.getByText('Host: Ada')).toBeVisible()
    await expect(panel.getByRole('button', { name: 'Host controls' })).toHaveCount(0)
    await panel.getByRole('button', { name: 'Actions for Ada' }).click()
    await expect(bora.getByRole('menuitem')).toHaveCount(0)
    await bora.getByRole('menuitemcheckbox', { name: 'Mute for me' }).click()
    await expect
      .poll(() =>
        bora.locator('audio[data-track="mic"]').evaluate((a: HTMLAudioElement) => a.volume),
      )
      .toBe(0)
    await bora.keyboard.press('Escape')
    await expect(panel.getByLabel('Muted for you only')).toBeVisible()
    await expect(footer(page, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
  })
})

test('a lock explains itself and turns nothing on again', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  const panel = await people(page)
  await expect(panel.getByRole('button', { name: 'Actions for Bora' })).toBeVisible()
  await panel.getByRole('button', { name: 'Host controls' }).click()
  await panel.getByLabel('Use the microphone').uncheck()
  await panel.getByLabel('Write in the chat').uncheck()

  await expect(notice(bora, 'The host does not allow microphones for guests')).toBeVisible()
  const mic = footer(bora, 'Microphone')
  await expect(mic).toHaveAttribute('aria-disabled', 'true')
  await expect(mic).toHaveAttribute('aria-pressed', 'false')
  // It looks disabled, but a press still says why. Playwright would wait for it to be enabled.
  await mic.click({ force: true })
  await expect(mic).toHaveAttribute('aria-pressed', 'false')
  await expect(notice(bora, 'The host does not allow microphones')).not.toHaveCount(0)
  await bora.keyboard.press('Control+d')
  await expect(mic).toHaveAttribute('aria-pressed', 'false')
  await bora.getByRole('button', { name: /^Chat/ }).click()
  await expect(bora.getByPlaceholder('The host turned off the chat for guests')).toBeVisible()

  await test.step('who comes later starts muted, without being told off', async () => {
    const cem = await person(browser, url, 'Cem')
    await expect(footer(cem, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
    await expect(footer(cem, 'Camera')).toHaveAttribute('aria-pressed', 'true')
    await expect(cem.locator('.notice', { hasText: 'microphone' })).toHaveCount(0)
    await cem.context().close()
  })

  await test.step('one person can be given the floor', async () => {
    await act(page, 'Bora', 'Ask to unmute')
    await expect(mic).not.toHaveAttribute('aria-disabled', 'true')
    await expect(mic).toHaveAttribute('aria-pressed', 'false')
    await notice(bora, 'Ada asks you').getByRole('button', { name: 'Turn on' }).click()
    await expect(mic).toHaveAttribute('aria-pressed', 'true')
  })

  await test.step('opening the lock leaves everything as it is', async () => {
    await panel.getByLabel('Use the camera').uncheck()
    const camera = footer(bora, 'Camera')
    await expect(camera).toHaveAttribute('aria-disabled', 'true')
    await panel.getByLabel('Use the camera').check()
    await expect(camera).not.toHaveAttribute('aria-disabled', 'true')
    await expect(camera).toHaveAttribute('aria-pressed', 'false')
  })
})

test('a removed person can be kept out and let back in', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  await expect(tile(page, 'Bora')).toBeVisible()
  const panel = await people(page)
  await act(page, 'Bora', 'Remove from the meeting')
  const dialog = page.getByRole('dialog', { name: 'Remove Bora?' })
  await expect(dialog.getByText('They can come back with the link.')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await dialog.getByLabel('Block this browser too').check()
  await expect(dialog.getByText('A private window or another device')).toBeVisible()
  await accessible(page)
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(
    bora.getByRole('heading', { name: 'The host removed you and blocked this browser' }),
  ).toBeVisible()
  await expect(tile(page, 'Bora')).toHaveCount(0)
  await expect(notice(page, 'Removed Bora')).toBeVisible()
  await expect(notice(page, 'Bora left')).toHaveCount(0)

  await join(bora, url, 'Somebody else')
  await expect(bora.getByRole('heading', { name: /blocked this browser/ })).toBeVisible()

  await panel.getByRole('button', { name: 'Host controls' }).click()
  await panel.getByRole('button', { name: 'Allow Bora again' }).click()
  await expect(panel.getByRole('button', { name: 'Allow Bora again' })).toHaveCount(0)
  await join(bora, url, 'Bora')
  await expect(tile(page, 'Bora')).toBeVisible()
})

test('a host hands over, and guests can still come in', async ({ browser, page }) => {
  const url = await start(page, { lobby: true })
  const bora = await person(browser, url, 'Bora')
  await page.getByRole('button', { name: 'Let in' }).click()
  await expect(tile(page, 'Bora')).toBeVisible()
  await page.getByRole('button', { name: 'Leave' }).click()
  const dialog = page.getByRole('dialog', { name: /Leave/ })
  await expect(dialog.getByRole('button', { name: 'End for everyone' })).toBeVisible()
  await accessible(page)
  await Promise.all([
    expect(notice(bora, 'You are a co-host now')).toBeVisible(),
    dialog.getByRole('button', { name: 'Bora' }).click(),
    expect(page.getByRole('heading', { name: 'You left the meeting' })).toBeVisible(),
  ])

  const cem = await person(browser, url, 'Cem')
  await bora.getByRole('button', { name: 'Let in' }).click()
  await expect(tile(cem, 'Bora')).toBeVisible()

  // A co-host just leaves. Ending the meeting stays with the host.
  await bora.getByRole('button', { name: 'Leave' }).click()
  await expect(bora.getByRole('heading', { name: 'You left the meeting' })).toBeVisible()
  const deniz = await person(browser, url, 'Deniz')
  await expect(deniz.getByText('Nobody who can let you in is here yet.')).toBeVisible()
  await accessible(deniz)
})

test('co-hosts are named and can be taken back', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  const panel = await people(page)
  await act(page, 'Bora', 'Make co-host')
  await expect(panel.getByRole('listitem').filter({ hasText: 'Bora' })).toContainText('Co-host')
  const theirs = await people(bora)
  await expect(theirs.getByRole('button', { name: 'Host controls' })).toBeVisible()
  await theirs.getByRole('button', { name: 'Actions for Ada' }).click()
  await expect(bora.getByRole('menuitem', { name: 'Remove from the meeting' })).toHaveCount(0)
  await bora.keyboard.press('Escape')
  await act(page, 'Bora', 'Take back co-host')
  await expect(theirs.getByRole('button', { name: 'Host controls' })).toHaveCount(0)
  await expect(notice(bora, 'You are not a co-host any more')).toBeVisible()
})

test('messages can be deleted by their author and by hosts', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  await bora.getByRole('button', { name: /^Chat/ }).click()
  const write = bora.getByLabel('Write a message')
  for (const text of ['first', 'second']) {
    await write.fill(text)
    await write.press('Enter')
    await expect(bora.getByRole('log').getByText(text)).toBeVisible()
  }
  await expect(page.getByRole('button', { name: 'Chat, 2 new messages' })).toBeVisible()
  await bora.getByRole('button', { name: 'Actions for your message' }).first().click()
  await bora.getByRole('menuitem', { name: 'Delete for everyone' }).click()
  await expect(bora.getByRole('log').getByText('first')).toHaveCount(0)
  await expect(page.getByRole('button', { name: /^Chat, 1 new/ })).toBeVisible()

  await page.getByRole('button', { name: /^Chat/ }).click()
  await page.getByLabel('Write a message').fill('mine')
  await page.keyboard.press('Enter')
  await expect(bora.getByRole('log').getByText('mine')).toBeVisible()
  await expect(bora.getByRole('button', { name: 'Actions for a message from Ada' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Actions for a message from Bora' }).click()
  await page.getByRole('menuitem', { name: 'Delete for everyone' }).click()
  await expect(bora.getByRole('log').getByText('second')).toHaveCount(0)
})

test('the host goes on with another device', async ({ browser, page }) => {
  await start(page)
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Invite' }).click()
  const dialog = page.getByRole('dialog', { name: 'Invite' })
  expect(await dialog.innerHTML()).not.toContain('#host=')
  await dialog.getByRole('button', { name: 'Show my host link' }).click()
  await expect(dialog.getByText('Whoever has this link controls the meeting')).toBeVisible()
  await accessible(page)
  const link = await dialog.getByLabel('Your host link').inputValue()
  expect(link).toContain('#host=')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Invite' }).click()
  await expect(dialog.getByRole('button', { name: 'Show my host link' })).toBeVisible()
  await page.keyboard.press('Escape')

  const phone = await person(browser, link, 'Ada on the phone')
  await people(phone)
  await expect(phone.getByRole('button', { name: 'Host controls' })).toBeVisible()
  expect(phone.url()).not.toContain('host=')
})

test('an AI can be silenced, and its keys made useless', async ({ page, baseURL }) => {
  const url = await start(page)
  const panel = page.getByRole('complementary')
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Invite' }).click()
  await page.getByRole('button', { name: 'Create a key' }).click()
  await page.getByRole('button', { name: 'Voice bot' }).click()
  const snippet = await page.getByRole('dialog').locator('pre').first().textContent()
  const hello = JSON.parse(snippet!.slice(snippet!.indexOf('{')))
  expect(url).toContain(hello.room)
  await page.keyboard.press('Escape')
  /** Joins, and gives the first answer. */
  const bot = async () => {
    const socket = new WebSocket(`${baseURL!.replace('http', 'ws')}/api/bot`)
    const first = new Promise<any>((resolve) => {
      socket.onmessage = (event) =>
        typeof event.data === 'string' && resolve(JSON.parse(event.data))
    })
    await new Promise((resolve) => (socket.onopen = resolve))
    socket.send(JSON.stringify({ ...hello, listen: false }))
    return first
  }
  expect((await bot()).type).toBe('joined')

  await people(page)
  await act(page, 'My bot', 'Silence')
  await expect(panel.getByLabel('Silenced')).toBeVisible()
  await act(page, 'My bot', 'Let speak')
  await expect(panel.getByLabel('Silenced')).toHaveCount(0)
  await act(page, 'My bot', 'Remove from the meeting')
  const dialog = page.getByRole('dialog', { name: 'Remove My bot?' })
  await dialog.getByLabel('Make all AI keys useless').check()
  await expect(dialog.getByText('no AI can join with a key made so far')).toBeVisible()
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(tile(page, 'My bot')).toHaveCount(0)
  expect((await bot()).type).toBe('error')
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Invite' }).click()
  await expect(page.getByRole('button', { name: 'Create a key' })).toBeVisible()
})

test('a new name reaches everybody and stays', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await person(browser, url, 'Bora')
  await people(bora)
  await act(bora, 'Bora', 'Change my name')
  await bora.getByRole('dialog').getByLabel('Your name').fill('Bora K.')
  await bora.keyboard.press('Enter')
  await expect(tile(page, 'Bora K.')).toBeVisible()
  await bora.getByRole('button', { name: 'Leave' }).click()
  await expect(bora.getByRole('heading', { name: 'You left' })).toBeVisible()
  await bora.goto(url)
  await expect(bora.getByLabel('Your name')).toHaveValue('Bora K.')
})

test('a changed browser cannot keep its camera on', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await visitor(browser)
  // This one does not listen when it is told to stop.
  await bora.addInitScript(() => {
    const Real = WebSocket
    window.WebSocket = class extends Real {
      constructor(url: string) {
        super(url)
        this.addEventListener('message', (event) => {
          if (typeof event.data === 'string' && JSON.parse(event.data).type === 'stopped')
            event.stopImmediatePropagation()
        })
      }
    } as typeof WebSocket
  })
  await join(bora, url, 'Bora')
  await expect.poll(() => frames(page)).toBeGreaterThan(3)
  await people(page)
  await act(page, 'Bora', 'Turn off camera')
  await expect.poll(() => frames(page)).toBe(0)
  // It still sends.
  await expect(footer(bora, 'Camera')).toHaveAttribute('aria-pressed', 'true')
  await new Promise((resolve) => setTimeout(resolve, 1000))
  expect(await frames(page)).toBe(0)
})

test('what a host turned off during a lost connection stays off', async ({ browser, page }) => {
  const url = await start(page)
  const bora = await visitor(browser)
  // Cuts the line on demand, and holds new ones back until told otherwise.
  await bora.addInitScript(() => {
    const Real = WebSocket
    ;(window as any).sockets = []
    window.WebSocket = class extends Real {
      constructor(url: string) {
        super((window as any).offline ? url.replace(/\/api\//, '/nowhere/') : url)
        ;(window as any).sockets.push(this)
      }
    } as typeof WebSocket
  })
  await join(bora, url, 'Bora')
  await expect(tile(page, 'Bora')).toBeVisible()
  await expect(tile(page, 'Bora').getByLabel('Muted')).toHaveCount(0)
  await bora.evaluate(() => {
    ;(window as any).offline = true
    ;(window as any).sockets.at(-1).close()
  })
  const panel = await people(page)
  await panel.getByRole('button', { name: 'Mute all guests' }).click()
  await expect(
    panel.getByRole('listitem').filter({ hasText: 'Bora' }).getByLabel('Muted'),
  ).toBeVisible()
  await bora.evaluate(() => ((window as any).offline = false))
  await expect(notice(bora, 'A host muted you while you were disconnected')).toBeVisible()
  await expect(footer(bora, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await expect(footer(bora, 'Camera')).toHaveAttribute('aria-pressed', 'true')
})

for (const theme of ['sky', 'forest'] as const) {
  test(`host controls pass the accessibility checks (${theme})`, async ({ browser, page }) => {
    await page.emulateMedia({
      colorScheme: theme === 'sky' ? 'light' : 'dark',
      reducedMotion: 'reduce',
    })
    const url = await start(page)
    await page.evaluate((name) => (document.documentElement.dataset.theme = name), theme)
    const bora = await person(browser, url, 'Bora')
    await bora.getByRole('button', { name: 'Raise hand' }).click()
    const panel = await people(page)
    await panel.getByRole('button', { name: 'Host controls' }).click()
    await panel.getByRole('button', { name: 'Set a password' }).click()
    await panel.getByLabel('New password').fill('open sesame')
    await accessible(page)
    await page.keyboard.press('Enter')
    await expect(panel.getByText('New guests need it')).toBeVisible()
    await expect(panel.getByRole('button', { name: 'Lower all hands' })).toBeVisible()
    await accessible(page)
    await panel.getByRole('button', { name: 'Actions for Bora' }).click()
    await expect(page.getByRole('menuitem', { name: 'Mute', exact: true })).toBeFocused()
    // Only the menu: a button that it half covers would count as too small.
    await accessible(page, '.menu:popover-open')
    await page.keyboard.press('Escape')
    await expect(panel.getByRole('button', { name: 'Actions for Bora' })).toBeFocused()
    await expect(
      page.locator('select, details, [title], input[type="range"]:not(.slider *)'),
    ).toHaveCount(0)
  })
}
