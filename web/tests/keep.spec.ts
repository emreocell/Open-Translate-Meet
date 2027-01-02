import AxeBuilder from '@axe-core/playwright'
import {
  choose,
  contents,
  examine,
  expect,
  phone,
  test,
  visitor,
  type Browser,
  type Page,
} from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.90' } })

const provider = `http://127.0.0.1:${Number(process.env.OTM_TEST_PORT ?? 8190) + 2}`

async function enter(page: Page, url: string, name: string, language = 'en') {
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await choose(page, 'Your language', language)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
}
async function host(page: Page) {
  const { id, hostKey } = await (await page.request.post('/api/rooms', { data: {} })).json()
  await enter(page, `/r/${id}#host=${encodeURIComponent(hostKey)}`, 'Ada')
  return `/r/${id}`
}
async function guest(browser: Browser, url: string, name: string, language = 'en') {
  const page = await visitor(browser)
  await enter(page, url, name, language)
  return page
}
const panel = (page: Page, name: string) =>
  page.locator('footer').getByRole('button', { name: new RegExp(`^${name}`) })
async function menu(page: Page, item: string) {
  await page.getByRole('button', { name: 'More' }).click()
  await page.getByRole('menuitem', { name: item }).click()
}
async function download(page: Page, button: ReturnType<Page['locator']>) {
  const saving = page.waitForEvent('download')
  await button.click()
  return saving
}
const text = async (...of: Parameters<typeof download>) =>
  (await contents(await download(...of))).toString()

async function accessible(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze()
  expect(violations.map((v) => [v.id, v.nodes.map((n) => n.html.slice(0, 160))])).toEqual([])
}

/** The files that lie in the storage of this site */
const held = (page: Page) =>
  page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    const names: string[] = []
    try {
      const folder: any = await root.getDirectoryHandle('recordings')
      for await (const name of folder.keys()) names.push(name)
    } catch {
      // There never was one.
    }
    return names
  })

/** Records until some seconds are on the disk. */
async function record(page: Page, seconds = '00:04') {
  await menu(page, 'Record the meeting')
  await expect(page.locator('header .recording time')).toHaveText(seconds, { timeout: 15_000 })
}

test('a recording outlives a crash of its page', async ({ page, context }) => {
  await host(page)
  await record(page, '00:06')
  await expect(page.locator('header .recording .size')).toHaveText(/\d (kB|MB)/)
  // Nothing of the page runs any more after this, like in a crash.
  await page.close()

  const later = await context.newPage()
  await later.goto('/')
  const left = later.locator('.left')
  await expect(left).toContainText('Recording from')
  await expect(left).toContainText('It is not saved yet.')
  const file = await download(later, left.getByRole('button', { name: 'Save' }))
  expect(file.suggestedFilename()).toMatch(/^[\w-]+-\d{4}-\d\d-\d\d\.(mp4|webm)$/)
  // It was cut off, and still says how long it is and can be played from everywhere.
  const found = await examine(later, await contents(file))
  expect(found.length).toBeGreaterThan(2.5)
  expect(found.length).toBeLessThan(60)
  expect(found.end).toBeCloseTo(found.length, 0)
  for (const [one] of found.looks) expect(one!.color).not.toEqual([0, 0, 0])
  await expect(left).toContainText('The recording is in your downloads.')

  await left.getByRole('button', { name: 'Delete recording' }).click()
  await expect(left.getByRole('button', { name: 'Keep it' })).toBeFocused()
  await left.getByRole('button', { name: 'Delete for good' }).click()
  await expect(left).toHaveCount(0)
  await expect.poll(() => held(later)).toEqual([])
  await later.reload()
  await expect(later.getByRole('button', { name: 'Start a meeting' })).toBeVisible()
  await expect(left).toHaveCount(0)
})

test('a reload in the middle of a recording loses nothing', async ({ page }) => {
  page.on('dialog', (dialog) => dialog.accept())
  await host(page)
  await record(page)
  await page.reload()
  await expect(page.getByText('This browser still has a recording from')).toBeVisible()
  const saving = page.waitForEvent('download')
  await page.locator('.notice').getByRole('button', { name: 'Save' }).click()
  expect((await examine(page, await contents(await saving))).length).toBeGreaterThan(1)
})

test('what nobody saved goes away after a week', async ({ page }) => {
  await page.goto('/')
  const day = 24 * 60 * 60 * 1000
  const old = `${Date.now() - 8 * day}.webm`
  const young = `${Date.now() - 6 * day}.webm`
  await page.evaluate(
    async (names) => {
      const root = await navigator.storage.getDirectory()
      const folder = await root.getDirectoryHandle('recordings', { create: true })
      for (const name of names) {
        const file = await (await folder.getFileHandle(name, { create: true })).createWritable()
        await file.write('something')
        await file.close()
      }
    },
    [old, young],
  )
  await page.reload()
  await expect(page.locator('.left li')).toHaveCount(1)
  await expect.poll(() => held(page)).toEqual([young])
})

test('a host picks where the recording goes', async ({ page }) => {
  // Stands in for the window of the system, which no test can answer.
  await page.addInitScript(() => {
    const w = window as any
    w.asked = []
    w.showSaveFilePicker = async (options: any) => {
      w.asked.push(options.suggestedName)
      if (w.asked.length === 1) throw new DOMException('', 'AbortError')
      const root = await navigator.storage.getDirectory()
      return root.getFileHandle('picked.video', { create: true })
    }
  })
  await host(page)
  await menu(page, 'Record the meeting')
  await expect.poll(() => page.evaluate(() => (window as any).asked.length)).toBe(1)
  await page.waitForTimeout(1000)
  // Whoever closes that window does not want to record.
  await expect(page.locator('header .recording')).toHaveCount(0)

  await record(page, '00:05')
  await menu(page, 'Stop and save the recording')
  await expect(page.getByText('The recording is saved as picked.video.')).toBeVisible()
  const data = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    const file = await (await root.getFileHandle('picked.video')).getFile()
    const bytes = new Uint8Array(await file.arrayBuffer())
    return bytes.reduce((all, b) => all + String.fromCharCode(b), '')
  })
  const found = await examine(page, Buffer.from(data, 'latin1'))
  expect(found.length).toBeGreaterThan(3)
  expect(found.end).toBeCloseTo(found.length, 0)
  await expect.poll(() => held(page)).toEqual([])
})

test('without a place on the disk the memory has to do, and the host knows', async ({ page }) => {
  await page.addInitScript(() => {
    navigator.storage.getDirectory = () => Promise.reject(new DOMException('', 'SecurityError'))
    // The worker has a storage of its own, which refuses as well.
    const Real = Worker
    window.Worker = class extends Real {
      postMessage(message: any) {
        super.postMessage(Array.isArray(message) ? ['', ''] : message)
      }
    } as typeof Worker
  })
  await host(page)
  await record(page)
  await expect(page.getByText('This browser can only keep the recording in memory.')).toBeVisible()
  const saving = page.waitForEvent('download')
  await menu(page, 'Stop and save the recording')
  const found = await examine(page, await contents(await saving))
  expect(found.length).toBeGreaterThan(2)
})

test('a full disk ends the recording, and what there is gets saved', async ({ page }) => {
  await page.addInitScript(() => {
    const Real = Worker
    window.Worker = class extends Real {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options)
        if (String(url).includes('tape')) (window as any).tape = this
      }
    } as typeof Worker
  })
  await host(page)
  await record(page)
  const saving = page.waitForEvent('download')
  await page.evaluate(() =>
    (window as any).tape.dispatchEvent(new MessageEvent('message', { data: 'failed' })),
  )
  await expect(page.getByText('There is no room left on this device')).toBeVisible()
  await expect(page.locator('header .recording')).toHaveCount(0)
  expect((await examine(page, await contents(await saving))).length).toBeGreaterThan(2)
})

interface Mail {
  to: string[]
  data: string
}
const mails = async (to: string): Promise<string[]> => {
  const all: Mail[] = await (await fetch(provider)).json()
  return all.filter((m) => m.to.includes(to)).map((m) => m.data)
}
/** One part of a mail as people read it */
function part(mail: string, type: string) {
  const from = mail.indexOf(`Content-Type: ${type}`)
  const [head, ...rest] = mail.slice(from).split('\r\n\r\n')
  const body = rest.join('\r\n\r\n').split('\r\n--')[0]!
  if (/base64/i.test(head!)) return Buffer.from(body, 'base64').toString()
  if (!/quoted-printable/i.test(head!)) return body
  const plain = body
    .replace(/=\r\n/g, '')
    .replace(/=([0-9A-F]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16)))
  return Buffer.from(plain, 'latin1').toString()
}

test('somebody gets the meeting by mail', async ({ browser, page }) => {
  const url = await host(page)
  const bora = await guest(browser, url, 'Bora', 'tr')
  await bora.emulateMedia({ reducedMotion: 'reduce' })
  const to = `bora-${Date.now()}@example.org`
  await panel(bora, 'Transcript').click()
  const aside = bora.getByRole('complementary', { name: 'Transcript' })
  await aside.getByRole('button', { name: 'Mail me the notes and the transcript' }).click()
  const address = aside.getByLabel('Mail address')
  await address.fill('bora')
  await aside.getByRole('button', { name: 'Send code' }).click()
  await expect(aside.getByRole('alert')).toHaveText('This is not a complete mail address.')
  await expect(address).toBeFocused()
  await accessible(bora)
  await address.fill(to)
  await address.press('Enter')

  const code = aside.getByLabel('Code from the mail')
  await expect(code).toBeFocused()
  await expect(aside.getByText(`A code is on its way to ${to}.`)).toBeVisible()
  await expect.poll(async () => (await mails(to)).length).toBe(1)
  const digits = /\b\d{6}\b/.exec(part((await mails(to))[0]!, 'text/plain'))![0]
  await code.fill(digits === '000000' ? '111111' : '000000')
  await code.press('Enter')
  await expect(aside.getByRole('alert')).toHaveText('This code is not right.')
  await accessible(bora)
  await code.fill(digits)
  await code.press('Enter')
  await expect(aside.getByText(`Your mail comes to ${to} when the meeting is over.`)).toBeVisible()
  // It is still so after a reload, and it concerns nobody else.
  await bora.reload()
  await aside.getByRole('button', { name: 'Mail me the notes and the transcript' }).click()
  await expect(aside.getByText(`Your mail comes to ${to}`)).toBeVisible()
  await expect(page.getByText(to)).toHaveCount(0)

  await expect(aside.locator('article').first()).toBeVisible()
  await panel(bora, 'Chat').click()
  await bora.getByPlaceholder('Write a message').fill('See you on Monday')
  await bora.keyboard.press('Enter')
  await expect(bora.getByText('See you on Monday')).toBeVisible()
  await page.getByRole('button', { name: 'Leave' }).click()
  await page.getByRole('button', { name: 'End for everyone' }).click()
  await expect(bora.getByText(`Your mail to ${to} is on its way.`)).toBeVisible()
  await expect.poll(async () => (await mails(to)).length).toBe(2)
  const words = part((await mails(to))[1]!, 'text/plain')
  expect(words).toContain('Günaydın')
  expect(words).toContain('See you on Monday')
})

test('the last page has everything to take along, on a phone too', async ({ browser, page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  const url = await host(page)
  const bora = await phone(browser, { width: 360, height: 740 })
  await enter(bora, url, 'Bora')
  await bora.getByRole('button', { name: /^Chat/ }).click()
  await bora.getByPlaceholder('Write a message').fill('Bring the plans')
  await bora.keyboard.press('Enter')
  await expect(bora.getByText('Bring the plans')).toBeVisible()
  await bora.getByRole('button', { name: 'Close' }).first().click()
  await panel(page, 'Transcript').click()
  await expect(page.locator('aside article').first()).toBeVisible()
  await page.getByRole('button', { name: 'Write notes' }).click()
  await expect(page.getByText('The notes are ready.').first()).toBeAttached()
  // The chat can be saved during the meeting as well.
  await page.locator('aside').getByRole('button', { name: 'Save transcript' }).click()
  const chat = await text(page, page.getByRole('menuitem', { name: 'Chat as text' }))
  expect(chat).toMatch(/^\[\d\d:\d\d:\d\d\] Bora: Bring the plans$/)

  await record(page)
  await page.getByRole('button', { name: 'Leave' }).click()
  const dialog = page.getByRole('dialog', { name: 'Leave the meeting?' })
  await expect(dialog.getByText('Your recording ends and is saved when you leave.')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Chat: As text' })).toBeVisible()
  await expect(dialog.getByRole('button', { name: /^Mail me/ })).toBeVisible()
  await accessible(page)
  const saving = page.waitForEvent('download')
  await dialog.getByRole('button', { name: 'End for everyone' }).click()
  await saving
  await expect(page.getByRole('heading', { name: 'Take it with you' })).toBeVisible()
  await accessible(page)
  await page.emulateMedia({ colorScheme: 'dark' })
  await accessible(page)
  expect(await text(page, page.getByRole('button', { name: 'Chat: As text' }))).toBe(chat)
  expect(await text(page, page.getByRole('button', { name: 'Notes: Save' }))).toContain('[en]')
  const lines = await text(page, page.getByRole('button', { name: 'Transcript: As text' }))
  expect(lines).toContain('Good morning')
  const again = await download(page, page.getByRole('button', { name: 'Save again' }))
  expect((await examine(page, await contents(again))).length).toBeGreaterThan(2)

  await expect(bora.getByRole('button', { name: 'Chat: As text' })).toBeVisible()
  const wide = await bora.evaluate(() => document.documentElement.scrollWidth)
  expect(wide).toBe(360)
})
