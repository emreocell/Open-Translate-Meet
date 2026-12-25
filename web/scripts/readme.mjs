// Draws the pictures for the README from readme.html: `pnpm readme`. Run `pnpm gallery` first.
import { chromium } from '@playwright/test'
import { writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { toWebp } from './webp.mjs'

const here = (path) => fileURLToPath(new URL(path, import.meta.url))
const out = process.argv[2] ?? here('../../docs/images')

const browser = await chromium.launch({ channel: process.env.PLAYWRIGHT_CHANNEL })
const lab = await browser.newPage()
const draw = async (id, name, colorScheme, scale = 2) => {
  const context = await browser.newContext({ colorScheme, deviceScaleFactor: scale })
  const page = await context.newPage()
  await page.goto(pathToFileURL(here('readme.html')).href)
  await page.evaluate(() => document.fonts.ready)
  const picture = page.locator(id)
  if (id === '#social') await picture.screenshot({ path: `${out}/${name}.jpg`, quality: 90 })
  else {
    const png = await picture.screenshot({ omitBackground: true })
    writeFileSync(`${out}/${name}.webp`, await toWebp(lab, png))
  }
  await context.close()
}
await Promise.all([
  draw('#banner', 'banner', 'light'),
  draw('#flow', 'flow-light', 'light'),
  draw('#flow', 'flow-dark', 'dark'),
  // GitHub asks for exactly this size, and takes no WebP.
  draw('#social', 'social', 'light', 1),
])
await browser.close()
