import { expect, test, visitor, type Page } from './fixtures'

// The server lets one address start only so many meetings, and each file starts several.
test.use({ extraHTTPHeaders: { 'X-Forwarded-For': '192.0.2.60' } })

/** Opens a meeting and goes in as its host. */
async function host(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  await expect(page.getByRole('button', { name: 'Leave' })).toBeVisible()
}

const chat = (page: Page) => page.getByRole('complementary', { name: 'Chat' })
const button = (page: Page, name: string) =>
  page.locator('footer').getByRole('button', { name: new RegExp(`^${name}`) })

test('a panel takes the keyboard in and gives it back to its button', async ({ page }) => {
  await host(page)
  await button(page, 'Chat').focus()
  await page.keyboard.press('Enter')
  await expect(chat(page)).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(chat(page).getByRole('button', { name: 'Close' })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(chat(page)).toBeHidden()
  await expect(button(page, 'Chat')).toBeFocused()

  // The shortcut does the same, and the space bar still opens the microphone afterwards.
  await page.keyboard.press('Alt+c')
  await expect(chat(page)).toBeFocused()
  await button(page, 'Microphone').click()
  await expect(button(page, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await page.keyboard.press('Alt+c')
  await page.keyboard.press('Alt+c')
  await expect(chat(page)).toBeFocused()
  await page.keyboard.down('Space')
  await expect(button(page, 'Microphone')).toHaveAttribute('aria-pressed', 'true')
  await page.keyboard.up('Space')
  await expect(button(page, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await expect(chat(page)).toBeVisible()
})

test('a panel over the whole window leaves nothing behind it to reach', async ({ page }) => {
  await host(page)
  await button(page, 'People').click()
  await page.setViewportSize({ width: 390, height: 844 })
  await button(page, 'Chat').click()
  await expect(chat(page)).toBeFocused()
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press('Tab')
    const behind = await page.evaluate(
      () => !!document.activeElement?.closest('header, main, footer'),
    )
    expect(behind).toBe(false)
  }
  // Wide enough again, everything next to the panel works.
  await page.setViewportSize({ width: 1280, height: 720 })
  await button(page, 'Microphone').click()
  await expect(button(page, 'Microphone')).toHaveAttribute('aria-pressed', 'false')
  await page.setViewportSize({ width: 390, height: 844 })
  await chat(page).getByRole('button', { name: 'Close' }).click()
  await expect(button(page, 'Chat')).toBeFocused()
})

test('the panel for the first one closes without losing the keyboard', async ({
  page,
  browser,
}) => {
  await host(page)
  const people = page.getByRole('complementary', { name: 'People' })
  await people.getByRole('button', { name: 'Close' }).focus()
  const bora = await visitor(browser)
  await bora.goto(page.url())
  await bora.getByLabel('Your name').fill('Bora')
  await bora.getByRole('button', { name: 'Join now' }).click()
  await expect(people).toBeHidden()
  await expect(button(page, 'People')).toBeFocused()
})

test('arrow keys move through a menu and skip what is hidden', async ({ page }) => {
  await host(page)
  const item = (name: string) => page.getByRole('menuitem', { name })
  await button(page, 'More').focus()
  await page.keyboard.press('Enter')
  await expect(item('Invite')).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await expect(item('Keyboard shortcuts')).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(item('Invite')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(button(page, 'More')).toBeFocused()

  // The arrow opens it too. After a click the focus stays, and the arrow goes in.
  await page.keyboard.press('ArrowDown')
  await expect(item('Invite')).toBeFocused()
  await page.keyboard.press('Escape')
  await button(page, 'More').click()
  await expect(item('Invite')).toBeVisible()
  await expect(button(page, 'More')).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(item('Invite')).toBeFocused()
  await page.keyboard.press('Escape')

  // Also at once after it closed, before the page has heard of that.
  await button(page, 'More').click()
  await expect(item('Invite')).toBeVisible()
  await button(page, 'More').evaluate((more: HTMLButtonElement) => {
    const menu = more.popoverTargetElement as HTMLElement
    menu.hidePopover()
    more.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))
  })
  await expect(item('Invite')).toBeFocused()
  await page.keyboard.press('Escape')

  // On a phone the reactions are part of it, and come first.
  await button(page, 'People').click()
  await page.setViewportSize({ width: 390, height: 844 })
  await button(page, 'More').focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('menuitem').first()).toBeFocused()
})
