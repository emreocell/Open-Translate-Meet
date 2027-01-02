import { readFile } from 'node:fs/promises'
import AxeBuilder from '@axe-core/playwright'
import { expect, phone, test, visitor, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.90' } })

const panel = (page: Page) => page.getByRole('complementary')
const log = (page: Page) => page.getByRole('log')

async function join(page: Page, url: string, name: string) {
  await page.goto(url)
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave', exact: true })).toBeVisible()
}

/** A meeting made for the test. Returns its link for guests, and the one for the host. */
async function meeting(page: Page) {
  const made = await page.request.post('/api/rooms', { data: {} })
  const { id, hostKey } = await made.json()
  return { url: `/r/${id}`, host: `/r/${id}#host=${hostKey}` }
}

async function chat(page: Page) {
  // The panel that greets the first person closes by itself when the second one comes.
  await expect(async () => {
    const attach = panel(page).getByRole('button', { name: 'Send files' })
    if (!(await attach.isVisible())) await page.getByRole('button', { name: /^Chat/ }).click()
    await expect(attach).toBeVisible({ timeout: 2000 })
  }).toPass()
}

/** A photo as a phone takes it: with the place in it, and lying on its side. */
async function photo(page: Page, name = 'Holiday.JPG', width = 3200, height = 1600) {
  const base64 = await page.evaluate(
    async ([width, height]) => {
      const canvas = Object.assign(document.createElement('canvas'), { width, height })
      const paint = canvas.getContext('2d')!
      paint.fillStyle = 'seagreen'
      paint.fillRect(0, 0, width!, height!)
      paint.fillStyle = 'gold'
      paint.fillRect(0, 0, width! / 2, height! / 2)
      return canvas.toDataURL('image/jpeg').split(',')[1]!
    },
    [width, height],
  )
  const plain = Buffer.from(base64, 'base64')
  // One entry: orientation 6, which means a quarter turn. The text stands for a place.
  const tiff = Buffer.from('4d4d002a00000008000101120003000000010006000000000000', 'hex')
  const exif = Buffer.concat([Buffer.from('Exif\0\0'), tiff, Buffer.from('SECRET-PLACE')])
  const head = Buffer.from([0xff, 0xe1, 0, exif.length + 2])
  const buffer = Buffer.concat([plain.subarray(0, 2), head, exif, plain.subarray(2)])
  return { name, mimeType: 'image/jpeg', buffer }
}
const pdf = {
  name: 'Angebot “März”.pdf',
  mimeType: 'application/pdf',
  buffer: Buffer.from('%PDF-1.7\n' + 'page '.repeat(2000)),
}

const choose = (page: Page, files: Parameters<ReturnType<Page['locator']>['setInputFiles']>[0]) =>
  panel(page).locator('input[type=file]').setInputFiles(files)

/** Gives files to the page the way the clipboard or the desktop does. */
const give = (
  page: Page,
  how: 'paste' | 'drop',
  file: { name: string; mimeType: string; buffer: Buffer },
) =>
  page.evaluate(
    ({ how, name, type, base64 }) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
      const data = new DataTransfer()
      data.items.add(new File([bytes], name, { type }))
      const target = document.querySelector('aside textarea')!
      const options = { bubbles: true, cancelable: true }
      if (how === 'paste') {
        const event = new ClipboardEvent('paste', { ...options, clipboardData: data })
        // Firefox hands over a copy without the files.
        if (!event.clipboardData?.files.length) {
          Object.defineProperty(event, 'clipboardData', { value: data })
        }
        target.dispatchEvent(event)
      } else {
        target.dispatchEvent(new DragEvent('dragover', { ...options, dataTransfer: data }))
        target.dispatchEvent(new DragEvent('drop', { ...options, dataTransfer: data }))
      }
    },
    { how, name: file.name, type: file.mimeType, base64: file.buffer.toString('base64') },
  )

async function accessible(page: Page) {
  // While something still fades in, its colours are not the ones people read.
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
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze()
  expect(violations.map((v) => [v.id, v.nodes.map((n) => n.html.slice(0, 160))])).toEqual([])
}

test('pictures and documents reach the others, and go with their message', async ({
  page,
  browser,
  browserName,
}) => {
  test.slow()
  const { url } = await meeting(page)
  await join(page, url, 'Ada')
  const bora = await visitor(browser)
  await join(bora, url, 'Bora')
  await chat(page)
  await chat(bora)

  await test.step('a picture and a document go out together with a text', async () => {
    await choose(page, [await photo(page), pdf])
    const drafts = panel(page).getByRole('list', { name: 'Files to send' })
    await expect(drafts.getByRole('listitem')).toHaveCount(2)
    await expect(panel(page).getByText('Pictures are made smaller')).toBeVisible()
    await expect(page.getByLabel('Write a message')).toBeFocused()
    await page.keyboard.type('From our trip')
    await page.keyboard.press('Enter')
    await expect(drafts).toBeHidden()
    await expect(page.getByLabel('Write a message')).toHaveValue('')
  })

  const large = log(bora).getByRole('button', { name: 'Open Holiday.webp' })
  await test.step('the others see the picture, upright, and without the place', async () => {
    await expect(large).toBeVisible()
    await expect(log(bora).getByText('From our trip')).toBeVisible()
    const size = await large
      .locator('img')
      .evaluate((i: HTMLImageElement) => [i.naturalWidth, i.naturalHeight])
    expect(size).toEqual([1280, 2560])
    const box = (await large.boundingBox())!
    expect(box.height).toBeLessThan(300)
    expect(box.width / box.height).toBeCloseTo(0.5, 1)
    const text = await large.locator('img').evaluate(async (i: HTMLImageElement) => {
      const canvas = Object.assign(document.createElement('canvas'), { width: 2, height: 2 })
      canvas.getContext('2d')!.drawImage(i, 0, 0, 2, 2)
      return [...canvas.getContext('2d')!.getImageData(0, 0, 2, 1).data]
    })
    // The gold corner moved to the right with the quarter turn.
    expect(text[4]! > 200 && text[0]! < 100).toBe(true)
  })

  await test.step('it opens in a large view, and can be saved', async () => {
    await large.click()
    const dialog = bora.getByRole('dialog', { name: 'Holiday.webp' })
    await expect(dialog.getByRole('img', { name: 'Picture: Holiday.webp' })).toBeVisible()
    await accessible(bora)
    const button = dialog.getByRole('button', { name: 'Download' })
    // Firefox saves WebP pictures too, but opens them in a tab, and tells Playwright of no download.
    if (browserName !== 'firefox') {
      const [download] = await Promise.all([bora.waitForEvent('download'), button.click()])
      expect(download.suggestedFilename()).toBe('Holiday.webp')
      const bytes = await readFile(await download.path())
      expect(bytes.subarray(8, 12).toString()).toBe('WEBP')
      expect(bytes.includes('SECRET-PLACE')).toBe(false)
    }
    await bora.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
    await expect(large).toBeFocused()
  })

  await test.step('the document is a card with a word of warning for the others', async () => {
    const warning = 'Open it only if you expect it.'
    await expect(log(bora).getByText(pdf.name)).toBeVisible()
    await expect(log(bora).getByText('PDF · 9.8 kB')).toBeVisible()
    await expect(log(bora).getByText(warning)).toBeVisible()
    await expect(log(page).getByText(warning)).toBeHidden()
    const saved = bora.waitForEvent('download')
    await log(bora)
      .getByRole('button', { name: `Download ${pdf.name}` })
      .click()
    const download = await saved
    expect(download.suggestedFilename()).toContain('.pdf')
    expect((await readFile(await download.path())).equals(pdf.buffer)).toBe(true)
  })

  await test.step('a reload changes nothing', async () => {
    await bora.reload()
    await chat(bora)
    await expect(large).toBeVisible()
    await choose(bora, { ...pdf, name: 'answer.pdf' })
    await panel(bora).getByRole('button', { name: 'Send', exact: true }).click()
    await expect(log(page).getByText('answer.pdf')).toBeVisible()
  })

  await test.step('deleting the message deletes the file', async () => {
    await log(page).getByRole('article').first().hover()
    await log(page).getByRole('button', { name: 'Actions for your message' }).first().click()
    await page.getByRole('menuitem', { name: 'Delete' }).click()
    await expect(large).toBeHidden()
    await expect(log(bora).getByText('From our trip')).toBeHidden()
    await expect(log(bora).getByText(pdf.name)).toBeVisible()
  })
})

test('notices about messages go once the chat is open', async ({ page, browser }) => {
  const { url } = await meeting(page)
  await join(page, url, 'Ada')
  const bora = await visitor(browser)
  await join(bora, url, 'Bora')
  await chat(page)
  for (const text of ['Hello', 'Are you there?']) {
    await page.getByLabel('Write a message').fill(text)
    await page.keyboard.press('Enter')
  }
  const notices = bora.locator('.notice', { hasText: 'Ada: ' })
  await expect(notices).toHaveCount(2)
  await chat(bora)
  // They pass by themselves as well, but only after five seconds.
  await expect(notices).toHaveCount(0, { timeout: 1500 })
  await expect(log(bora).getByText('Are you there?')).toBeVisible()
})

test('files can be pasted and dropped, and what may not pass says why', async ({ page }) => {
  const { url } = await meeting(page)
  await join(page, url, 'Ada')
  await chat(page)
  const drafts = panel(page).getByRole('list', { name: 'Files to send' })

  await give(page, 'paste', await photo(page, 'image.jpeg', 40, 40))
  await give(page, 'drop', { ...pdf, name: 'plan.pdf' })
  await expect(drafts.getByRole('listitem')).toHaveCount(2)
  await drafts.getByRole('button', { name: 'Remove plan.pdf' }).click()
  await expect(drafts.getByRole('listitem')).toHaveCount(1)
  await expect(page.getByLabel('Write a message')).toBeFocused()

  // Known before anything is sent
  await choose(page, { name: 'invoice.pdf.exe', mimeType: 'application/pdf', buffer: pdf.buffer })
  await expect(panel(page).getByRole('alert')).toHaveText(
    'invoice.pdf.exe: This kind of file cannot be sent here.',
  )
  await accessible(page)

  // A program with another name passes here, and not on the server.
  const program = { name: 'bad.pdf', mimeType: 'application/pdf', buffer: Buffer.from('MZ\x90\0') }
  await choose(page, [program, { ...pdf, name: 'good.pdf' }])
  await page.keyboard.type('Here they are')
  await page.keyboard.press('Enter')
  const failed = log(page).getByRole('group', { name: 'Sending bad.pdf' })
  await expect(failed.getByRole('alert')).toHaveText('This kind of file cannot be sent here.')
  await expect(log(page).getByText('good.pdf')).toBeVisible()
  await expect(log(page).getByText('Here they are')).toBeVisible()
  await accessible(page)
  await failed.getByRole('button', { name: 'Try again' }).click()
  await expect(failed.getByRole('alert')).toBeVisible()
  await failed.getByRole('button', { name: 'Cancel' }).click()
  await expect(failed).toBeHidden()
  await expect(page.getByLabel('Write a message')).toBeFocused()
})

test('an upload shows how far it is and can be cancelled', async ({ page }) => {
  const { url } = await meeting(page)
  await join(page, url, 'Ada')
  await chat(page)
  // Never answered, like a line that hangs
  await page.route('**/files', () => {})
  await choose(page, pdf)
  await page.keyboard.type('Not yet')
  await panel(page).getByRole('button', { name: 'Send', exact: true }).click()
  const out = log(page).getByRole('group', { name: `Sending ${pdf.name}` })
  await expect(out.getByRole('progressbar')).toBeVisible()
  await accessible(page)
  await out.getByRole('button', { name: 'Cancel' }).click()
  await expect(out).toBeHidden()
  // What was written comes back.
  await expect(page.getByLabel('Write a message')).toHaveValue('Not yet')
})

for (const colorScheme of ['light', 'dark'] as const) {
  test(`files fit on a phone (${colorScheme})`, async ({ browser, browserName, page }) => {
    test.skip(browserName === 'firefox', 'Playwright has no phones in Firefox')
    test.slow()
    const { url } = await meeting(page)
    const mobile = await phone(browser, { width: 360, height: 740 })
    await mobile.emulateMedia({ colorScheme, reducedMotion: 'reduce' })
    await join(mobile, url, 'Ada')
    await join(page, url, 'Bora')
    await chat(mobile)
    await chat(page)
    await choose(page, [
      await photo(page, 'wide.jpg', 200, 2000),
      { ...pdf, name: `${'long'.repeat(30)}.pdf` },
    ])
    await page.keyboard.press('Enter')
    const picture = log(mobile).getByRole('button', { name: 'Open wide.webp' })
    await expect(picture).toBeVisible()
    await expect(log(mobile).getByText(/^(long)+\.pdf$/)).toBeVisible()
    await choose(mobile, [pdf, await photo(mobile, 'photo.jpg', 400, 300)])
    await accessible(mobile)
    const overflows = () =>
      mobile.evaluate(() =>
        [...document.querySelectorAll('aside, aside *')]
          .filter((e) => {
            const { left, right, width } = e.getBoundingClientRect()
            return width > 1 && (left < -0.5 || right > innerWidth + 0.5)
          })
          .map((e) => e.outerHTML.slice(0, 120)),
      )
    expect(await overflows()).toEqual([])
    await panel(mobile).getByRole('button', { name: 'Send', exact: true }).tap()
    await expect(log(page).getByText(pdf.name)).toBeVisible()
    await picture.tap()
    const dialog = mobile.getByRole('dialog', { name: 'wide.webp' })
    await expect(dialog.getByRole('button', { name: 'Download' })).toBeInViewport()
    await accessible(mobile)
  })
}

test('hosts decide whether guests send files', async ({ page, browser }) => {
  const { url, host } = await meeting(page)
  await join(page, host, 'Ada')
  const bora = await visitor(browser)
  await join(bora, url, 'Bora')
  await chat(bora)
  await page.getByRole('button', { name: /^People/ }).click()
  await panel(page).getByText('Host controls').click()
  await panel(page).getByRole('switch', { name: 'Send files' }).uncheck()
  const off = panel(bora).getByRole('button', { name: 'The host turned off files for guests' })
  await expect(off).toHaveAttribute('aria-disabled', 'true')
  await give(bora, 'drop', pdf)
  await expect(panel(bora).getByRole('list', { name: 'Files to send' })).toBeHidden()
  await bora.getByLabel('Write a message').fill('Only words')
  await bora.keyboard.press('Enter')
  await expect(log(bora).getByText('Only words')).toBeVisible()
  await chat(page)
  await expect(log(page).getByText('Only words')).toBeVisible()
})
