import AxeBuilder from '@axe-core/playwright'
import { expect, test, visitor, type Locator, type Page } from './fixtures'

test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.16' } })

async function join(page: Page, name: string) {
  await page.getByLabel('Your name').fill(name)
  await page.getByRole('button', { name: 'Join now' }).click()
}

/** A real paste, as from a spreadsheet or a document */
async function paste(field: Locator, text: string) {
  await field.fill(text)
  await field.press('ControlOrMeta+a')
  await field.press('ControlOrMeta+x')
  await expect(field).toHaveValue('')
  await field.press('ControlOrMeta+v')
}

async function accessible(page: Page) {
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

const change = (page: Page) => page.getByRole('button', { name: 'Change: Names and terms' })
const field = (page: Page) => page.getByRole('textbox', { name: 'Names and terms' })
const save = (page: Page) => page.getByRole('dialog').getByRole('button', { name: 'Save' })
const controls = (page: Page) => page.getByRole('complementary')

test('hosts keep a list of names and terms, guests never see it', async ({ browser, page }) => {
  // It checks the accessibility of five states.
  test.slow()
  await page.goto('/')
  await test.step('it can come with a new meeting', async () => {
    await page.getByRole('button', { name: 'Options' }).click()
    await change(page).click()
    await field(page).fill('Webioo')
    await accessible(page)
    await save(page).click()
    await expect(page.getByRole('button', { name: 'Options' })).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(page.getByText('1 entry')).toBeVisible()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Start a meeting' }).click()
    await page.waitForURL(/\/r\//)
  })
  await join(page, 'Ada')
  await expect(page.getByText('You are the first one here.')).toBeVisible()
  const bora = await visitor(browser)
  await bora.goto(page.url())
  await join(bora, 'Bora')
  for (const one of [page, bora]) {
    await expect(one.getByRole('button', { name: /^People, 2/ })).toBeVisible()
    await one.getByRole('button', { name: /^People/ }).click()
  }
  const fold = (page: Page) => controls(page).getByRole('button', { name: 'Host controls' })
  await fold(page).click()
  await expect(controls(page)).toContainText('1 entry')

  await test.step('many lines can be pasted at once', async () => {
    await change(page).click()
    await expect(field(page)).toBeFocused()
    await expect(field(page)).toHaveValue('Webioo')
    await paste(
      field(page),
      'Webioo\n\n  Cloud   Run \nsprint\tes: carrera\nwebioo\nkick-off = Start\n',
    )
    await accessible(page)
    await save(page).click()
    await expect(page.getByRole('dialog')).toBeHidden()
    await expect(controls(page)).toContainText('4 entries')
    await change(page).click()
    await expect(field(page)).toHaveValue(
      'webioo\nCloud Run\nsprint = es: carrera\nkick-off = Start',
    )
  })

  await test.step('what is too much is said, and a slip loses nothing', async () => {
    const long = Array.from({ length: 101 }, (_, i) => `term ${i}`).join('\n')
    await field(page).fill(long)
    await save(page).click()
    await expect(page.getByRole('alert')).toContainText('at most 100 lines')
    await expect(field(page)).toBeFocused()
    await expect(field(page)).toHaveAttribute('aria-invalid', 'true')
    await accessible(page)
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog')).toBeHidden()
    await expect(controls(page)).toContainText('4 entries')
    await change(page).click()
    await expect(field(page)).toHaveValue(long)
    await field(page).fill('str0m')
    await expect(page.getByRole('alert')).toBeHidden()
    await save(page).click()
    await expect(controls(page)).toContainText('1 entry')
  })

  await test.step('a co-host gets the list, and loses it again', async () => {
    await expect(fold(bora)).toBeHidden()
    const act = async (action: string) => {
      await controls(page).getByRole('button', { name: 'Actions for Bora' }).click()
      await page.getByRole('menuitem', { name: action }).click()
    }
    await act('Make co-host')
    await fold(bora).click()
    await change(bora).click()
    await expect(field(bora)).toHaveValue('str0m')
    await field(bora).fill('')
    await save(bora).click()
    await expect(controls(page)).toContainText('None yet')
    await act('Take back co-host')
    await expect(fold(bora)).toBeHidden()
  })
})

for (const [locale, scheme] of [
  ['en-US', 'dark'],
  ['ar', 'light'],
] as const) {
  test.describe(`on a small phone, ${locale}`, () => {
    test.use({ locale, colorScheme: scheme, viewport: { width: 360, height: 640 } })
    test('the list fits', async ({ page, baseURL }) => {
      const data = { glossary: 'Cloud Run\nsprint = es: carrera' }
      const room = await (await page.request.post(`${baseURL}/api/rooms`, { data })).json()
      await page.goto(`/r/${room.id}#host=${encodeURIComponent(room.hostKey)}`)
      await page.locator('#name').fill('Ada')
      await page.locator('#name').press('Enter')
      const words = (await import(`../src/locales/${locale === 'ar' ? 'ar' : 'en'}.ts`)).default
      await page.getByRole('button', { name: new RegExp(`^${words.people}`) }).click()
      await page.getByRole('button', { name: words.hostControls }).click()
      await page.locator('.part button[aria-haspopup="dialog"]').click()
      const list = page.locator('dialog[open]')
      await expect(list.getByRole('textbox')).toHaveValue('Cloud Run\nsprint = es: carrera')
      await accessible(page)
      const box = (await list.boundingBox())!
      expect(box.x).toBeGreaterThanOrEqual(0)
      expect(box.x + box.width).toBeLessThanOrEqual(360)
      expect(await list.evaluate((d) => d.scrollWidth - d.clientWidth)).toBe(0)
      await expect(list.locator('.button.primary')).toBeInViewport({ ratio: 1 })
    })
  })
}
