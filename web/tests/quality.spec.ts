import AxeBuilder from '@axe-core/playwright'
import { choose, expect, test, type Page } from './fixtures'

// The server lets one address start only so many meetings, and each file starts several.
test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.40' } })

/** Automatic checks catch part of the accessibility problems. Keyboard and screen readers still need people. */
async function accessible(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze()
  expect(violations.map((v) => [v.id, v.nodes.map((n) => n.html.slice(0, 160))])).toEqual([])
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(`every screen passes the accessibility checks (${colorScheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' })
    await page.goto('/')
    await accessible(page)
    await page.getByRole('button', { name: 'Options' }).click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Start a meeting' }).click()
    await page.getByLabel('Your name').fill('Ada')
    await accessible(page)
    await page.getByLabel('Your language').click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Interpreter options' }).click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Camera and sound' }).click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Join now' }).click()
    await expect(page.getByText('You are the first one here.')).toBeVisible()
    for (const panel of ['People', 'Chat', 'Transcript']) {
      await page.getByRole('button', { name: new RegExp(`^${panel}`) }).click()
      await accessible(page)
    }
    await page.getByRole('button', { name: /language and interpreter/i }).click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'More', exact: true }).click()
    await page.getByRole('menuitem', { name: 'Invite' }).click()
    await page.getByRole('button', { name: 'Create a key' }).click()
    await accessible(page)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Leave' }).click()
    await expect(page.getByRole('heading', { name: 'You left the meeting' })).toBeVisible()
    await accessible(page)
  })
}

for (const [width, height] of [
  [1915, 877],
  [1366, 650],
  [1093, 530],
  [768, 1024],
  [844, 390],
  [390, 664],
  [320, 568],
] as const) {
  test(`every screen fits ${width} × ${height} without scrolling`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    const fits = async () => {
      const { scrollWidth, scrollHeight } = await page.evaluate(() => {
        const { scrollWidth, scrollHeight } = document.documentElement
        return { scrollWidth, scrollHeight }
      })
      expect({ scrollWidth, scrollHeight }).toEqual({ scrollWidth: width, scrollHeight: height })
    }
    await page.goto('/')
    await expect(page.getByRole('button', { name: 'Join', exact: true })).toBeInViewport()
    await fits()
    await page.getByRole('button', { name: 'Start a meeting' }).click()
    await page.getByLabel('Your name').fill('Ada')
    await expect(page.getByRole('button', { name: 'Join now' })).toBeInViewport({ ratio: 1 })
    await fits()
    await page.getByRole('button', { name: 'Join now' }).click()
    await expect(page.getByRole('button', { name: 'Leave' })).toBeInViewport({ ratio: 1 })
    await fits()
  })
}

test('More opens on its first visible item and skips hidden reactions', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  const more = page.getByRole('button', { name: 'More', exact: true })
  const menu = page.getByRole('menu', { name: 'More' })
  const first = menu.getByRole('menuitem', { name: 'Invite' })
  const last = menu.getByRole('menuitem', { name: 'Keyboard shortcuts' })

  await more.focus()
  await page.keyboard.press('Enter')
  await expect(first).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await expect(last).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(first).toBeFocused()
  await page.keyboard.press('End')
  await expect(last).toBeFocused()
  await page.keyboard.press('Home')
  await expect(first).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(more).toBeFocused()
})

test('lists work with the keyboard and find languages by either name', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  const field = page.getByLabel('Your language')
  await field.focus()
  await page.keyboard.press('ArrowDown')
  await page.keyboard.type('turkish')
  await expect(page.getByRole('option')).toHaveCount(1)
  await page.keyboard.press('Enter')
  await expect(field).toHaveText('Türkçe')
  await expect(field).toBeFocused()
  await page.keyboard.press('Enter')
  await page.keyboard.type('zzz')
  await expect(page.getByText('Nothing found')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(field).toHaveText('Türkçe')
  await choose(page, 'Language of the app', 'tr')
  await expect(page.getByRole('button', { name: 'Şimdi katıl' })).toBeVisible()
})

test('a list that opens again right after a choice loses no letters', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  const field = page.getByLabel('Your language')
  await field.focus()
  await page.keyboard.press('ArrowDown')
  await expect(page.getByRole('combobox', { name: 'Search' })).toBeFocused()
  // Both keys in one go, before the browser gets to tell that the list has closed.
  const open = await field.evaluate((button) => {
    const press = () =>
      document.activeElement!.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }),
      )
    press()
    button.focus()
    return !press()
  })
  expect(open).toBe(true)
  await page.keyboard.type('zzz')
  await expect(page.getByText('Nothing found')).toBeVisible()
})

test('no element looks like the browser made it', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByText('Type your name first.')).toBeVisible()
  await expect(page.getByLabel('Your name')).toBeFocused()
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  // The page before the meeting has a camera button too.
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
  await page.getByRole('button', { name: 'Camera', exact: true }).hover()
  await expect(page.locator('.tip')).toContainText('Camera')
  await expect(
    page.locator('select, details, [title], input[type="range"]:not(.slider *)'),
  ).toHaveCount(0)
})

test('a theme and a mode stay after a reload', async ({ page }) => {
  await page.goto('/')
  const html = page.locator('html')
  await expect(html).toHaveAttribute('data-theme', 'sky')
  await page.getByRole('button', { name: 'Appearance' }).click()
  await page.getByText('Forest', { exact: true }).click()
  await page.getByText('Dark', { exact: true }).click()
  await page.reload()
  await expect(html).toHaveAttribute('data-theme', 'forest')
  await expect(page.locator('meta[name="color-scheme"]')).toHaveAttribute('content', 'dark')
})

test('the example conversation stays calm while people use the page', async ({ page }) => {
  await page.goto('/')
  const example = page.locator('figure')
  await expect(example).toBeVisible()
  await example.evaluate(async (figure) => {
    // On a slow machine the animations have not begun yet, and beginning is no restart.
    await Promise.all(figure.getAnimations({ subtree: true }).map((a) => a.ready))
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame)
    ;(window as any).restarts = 0
    for (const type of ['animationstart', 'animationcancel']) {
      figure.addEventListener(type, () => (window as any).restarts++, true)
    }
  })
  const size = await example.locator('.said').boundingBox()
  await page.getByRole('button', { name: 'Start a meeting' }).hover()
  await page.waitForTimeout(700)
  await page.getByRole('button', { name: 'Options' }).click()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Join', exact: true }).click()
  await expect(example.locator('.said .now')).toHaveText('The new version is ready to ship.')
  expect(await page.evaluate(() => (window as any).restarts)).toBe(0)
  expect(await example.locator('.said').boundingBox()).toEqual(size)
})
