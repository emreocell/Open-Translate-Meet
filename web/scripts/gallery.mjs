// Takes the screenshots for the README: `pnpm gallery [folder]`.
//
// It runs the real server and real browsers. Only the translations are scripted, through the same
// adapter protocol that docs/PROVIDERS.md describes, so the pictures need no API key.
import { chromium } from '@playwright/test'
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import WebSocket, { WebSocketServer } from 'ws'
import { toWebp } from './webp.mjs'

const here = fileURLToPath(new URL('.', import.meta.url))
const out = resolve(process.argv[2] ?? join(here, '../../docs/images'))
const binary = resolve(process.env.OTM_BIN ?? join(here, '../../target/debug/otm'))
const base = 'http://localhost:8199'
mkdirSync(out, { recursive: true })
const wait = (ms) => new Promise((r) => setTimeout(r, ms))

const face = (file) =>
  `data:image/webp;base64,${readFileSync(join(here, 'people', `${file}.webp`), 'base64')}`
const person = (lang, file, seed) => ({
  lang,
  look: { listening: face(`${file}-listening`), speaking: face(`${file}-speaking`), seed },
})
const CAST = {
  Maya: person('en', 'maya', 1),
  Kenji: person('ja', 'kenji', 2),
  Lucía: person('es', 'lucia', 3),
  Deniz: person('tr', 'deniz', 4),
}
const TALKS = [
  {
    by: 'Maya',
    from: 'en',
    en: 'The new version is ready. Shall we ship it on Monday?',
    tr: 'Yeni sürüm hazır. Pazartesi yayınlayalım mı?',
    ja: '新しいバージョンができました。月曜日にリリースしましょうか？',
    es: 'La nueva versión está lista. ¿La publicamos el lunes?',
  },
  {
    by: 'Kenji',
    from: 'ja',
    ja: '月曜日は大丈夫です。テストは全部終わりました。',
    en: 'Monday works for me. All the tests are done.',
    tr: 'Pazartesi bana uyar. Testlerin hepsi bitti.',
    es: 'El lunes me va bien. Todas las pruebas están terminadas.',
  },
  {
    by: 'Lucía',
    from: 'es',
    es: 'Perfecto. Yo preparo el anuncio para los clientes.',
    en: 'Perfect. I will prepare the announcement for customers.',
    tr: 'Harika. Müşterilere duyuruyu ben hazırlarım.',
    ja: '完璧です。お客様へのお知らせは私が準備します。',
  },
]
const CHATS = [
  {
    from: 'es',
    es: 'Aquí está el borrador del anuncio',
    en: 'Here is the draft of the announcement',
    tr: 'Duyurunun taslağı burada',
    ja: 'お知らせの下書きです',
  },
  {
    from: 'tr',
    tr: 'Çok iyi olmuş, eline sağlık! 👏',
    en: 'This turned out great, well done! 👏',
    ja: 'とても良いですね、お疲れさまでした！👏',
    es: '¡Ha quedado genial, buen trabajo! 👏',
  },
  {
    from: 'en',
    en: 'Noted: release on Monday, Lucía writes the announcement.',
    tr: 'Not aldım: yayın pazartesi, duyuruyu Lucía yazıyor.',
    ja: '記録しました：月曜日にリリース、お知らせはルシアさん。',
    es: 'Anotado: publicación el lunes, Lucía escribe el anuncio.',
  },
]

// The adapter: whoever speaks says the current line.
let current = TALKS[0]
const adapter = new WebSocketServer({ port: 8198 })
adapter.on('connection', (socket) => {
  let target = null
  let said = null
  socket.on('message', async (data, binary) => {
    if (!binary) {
      const message = JSON.parse(data)
      if (message.type !== 'start') return
      target = message.target
      return socket.send(JSON.stringify({ type: 'ready' }))
    }
    if (said === current) return
    const line = (said = current)
    const send = (type, text, lang) => socket.send(JSON.stringify({ type, text, lang }))
    send('source', line[line.from], line.from)
    if (target && target !== line.from) send('translation', line[target])
  })
})
const texts = createServer(async (request, response) => {
  let body = ''
  for await (const part of request) body += part
  const [system, user] = JSON.parse(body).messages.map((m) => m.content)
  const lang = /code (\w+)/.exec(system)[1]
  const chat = CHATS.find((c) => c[c.from] === user)
  const content = system.includes('meeting notes')
    ? '## Summary\nThe new version is ready and all tests are done.\n\n## Decisions\n- Release on Monday\n\n## Action items\n- Lucía: prepare the announcement for customers'
    : (chat?.[lang] ?? user)
  response.setHeader('content-type', 'application/json')
  response.end(JSON.stringify({ choices: [{ message: { content } }] }))
}).listen(8197)

const server = spawn(
  binary,
  [
    '--listen',
    '127.0.0.1:8199',
    '--media-port',
    '3499',
    '--public-ip',
    '127.0.0.1',
    '--data-dir',
    mkdtempSync(join(tmpdir(), 'otm-')),
  ],
  {
    env: {
      ...process.env,
      OTM_CONFIG: 'none',
      OTM_SPEECH: 'bridge',
      OTM_SPEECH_URL: 'ws://127.0.0.1:8198',
      OTM_TEXT: 'openai',
      OTM_TEXT_URL: 'http://127.0.0.1:8197',
      OTM_TEXT_MODEL: 'scripted',
    },
    stdio: 'inherit',
  },
)
const browser = await chromium.launch({
  channel: process.env.PLAYWRIGHT_CHANNEL,
  args: ['--autoplay-policy=no-user-gesture-required'],
})

try {
  while (!(await fetch(`${base}/health`).catch(() => null))) await wait(100)
  const portrait = readFileSync(join(here, 'portrait.js'), 'utf8')
    .replace(/^\/\/.*\n/gm, '')
    .replace(/^;/, '')
  const desk = { width: 1440, height: 900 }
  const phone = { width: 390, height: 844 }
  const open = async (name, options = {}) => {
    const context = await browser.newContext({
      viewport: desk,
      deviceScaleFactor: Number(process.env.GALLERY_SCALE ?? 2),
      locale: CAST[name]?.lang ?? 'en',
      reducedMotion: 'reduce',
      ...options,
    })
    const page = await context.newPage()
    page.on('pageerror', (error) => console.error(name, error))
    if (CAST[name]) await page.addInitScript(`(${portrait})(${JSON.stringify(CAST[name].look)})`)
    return page
  }
  const lab = await browser.newPage()
  const shot = async (page, name) =>
    writeFileSync(join(out, `${name}.webp`), await toWebp(lab, await page.screenshot()))

  for (const colorScheme of ['light', 'dark']) {
    const page = await open('Maya', { colorScheme })
    await page.goto(base)
    await page.evaluate(() => document.fonts.ready)
    await shot(page, `home-${colorScheme}`)
    await page.context().close()
  }

  const views = []
  for (const theme of ['sky', 'dusk', 'forest', 'ember', 'rose', 'graphite']) {
    const page = await open('Maya', { viewport: { width: 1200, height: 750 } })
    await page.addInitScript(
      (theme) => localStorage.setItem('otm:settings', JSON.stringify({ theme })),
      theme,
    )
    await page.goto(base)
    await page.evaluate(() => document.fonts.ready)
    await wait(300)
    views.push((await page.screenshot()).toString('base64'))
    await page.context().close()
  }
  const sheet = await open('themes', { viewport: { width: 1280, height: 546 } })
  await sheet.setContent(`<style>
    body { margin: 0; display: grid; grid-template-columns: repeat(3, 1fr); gap: 14px; }
    img { inline-size: 100%; border-radius: 14px; }
  </style>${views.map((view) => `<img src="data:image/png;base64,${view}">`).join('')}`)
  writeFileSync(
    join(out, 'themes.webp'),
    await toWebp(lab, await sheet.screenshot({ omitBackground: true, fullPage: true })),
  )
  await sheet.context().close()

  const maya = await open('Maya', { locale: 'en-US' })
  await maya.goto(base)
  await maya.getByRole('button', { name: 'Options' }).click()
  await maya.getByLabel('Meeting name').fill('Release planning')
  await maya.keyboard.press('Escape')
  await maya.getByRole('button', { name: 'Start a meeting' }).click()
  await maya.waitForURL(/\/r\//)
  const url = maya.url().split('#')[0]
  await maya.locator('input[autocomplete="name"], input').first().fill('Maya')
  await wait(400)
  await shot(maya, 'lobby')

  const people = { Maya: maya }
  for (const name of ['Kenji', 'Lucía', 'Deniz']) {
    // Deniz is on a phone.
    const mobile = name === 'Deniz' && {
      viewport: phone,
      hasTouch: true,
      isMobile: true,
      deviceScaleFactor: 3,
    }
    people[name] = await open(name, mobile || {})
    await people[name].goto(url)
  }
  for (const [name, page] of Object.entries(people)) {
    await page.locator('form input').first().fill(name)
    await page.locator('form button[type="submit"], form .primary').first().click()
    await page.locator('.room').waitFor()
  }

  // An AI agent joins through the bot door, with a key for this room only.
  await maya.getByRole('button', { name: 'More' }).click()
  await maya.getByRole('menuitem', { name: 'Invite' }).click()
  await maya.getByRole('button', { name: 'Create a key' }).click()
  const command = maya.locator('dialog[open]').getByText(/otm_/).first()
  const token = /otm_[\w-]+/.exec(await command.innerText())[0]
  await maya.evaluate(() => (window.scrollTo(0, 0), document.activeElement?.blur()))
  // The first seconds of a call are blurry, and full of notices.
  await maya.waitForTimeout(6000)
  await shot(maya, 'invite-ai')
  await maya.keyboard.press('Escape')
  const bot = new WebSocket(`${base.replace('http', 'ws')}/api/bot`)
  await new Promise((r) => bot.on('open', r))
  bot.send(
    JSON.stringify({
      type: 'join',
      room: url.split('/').pop(),
      name: 'Scribe',
      language: 'en',
      token,
    }),
  )

  await wait(6500)
  const say = async (talk, then) => {
    current = talk
    await people[talk.by].evaluate(() => window.talk(true))
    await wait(1600)
    await then?.()
    await people[talk.by].evaluate(() => window.talk(false))
    // The server listens a moment longer, in case a sentence goes on.
    await wait(3200)
  }
  await say(TALKS[0], async () => {
    await shot(people.Deniz, 'phone-meeting')
  })
  await say(TALKS[1], async () => {
    await maya.mouse.move(700, 895)
    await maya.evaluate(() => document.activeElement?.blur())
    await shot(maya, 'meeting')
  })
  await say(TALKS[2])

  const write = async (page, chat) => {
    await page.locator('aside textarea, aside input[type="text"]').first().fill(chat[chat.from])
    await page.keyboard.press('Enter')
    await wait(500)
  }
  await maya.getByRole('button', { name: /^Chat/ }).click()
  for (const page of [people.Lucía, people.Deniz]) {
    await page.locator('footer .end button').nth(1).click()
  }
  await write(people.Lucía, CHATS[0])
  await write(people.Deniz, CHATS[1])
  bot.send(JSON.stringify({ type: 'chat', text: CHATS[2].en }))
  await wait(700)
  await shot(maya, 'chat')
  await shot(people.Deniz, 'phone-chat')
  await maya.getByRole('button', { name: 'Transcript' }).click()
  await wait(300)
  await shot(maya, 'transcript')
  await maya.getByRole('button', { name: 'Write notes' }).click()
  await wait(700)
  await shot(maya, 'notes')
  await maya.getByRole('button', { name: /^People/ }).click()
  await wait(300)
  await shot(maya, 'people')
  await maya.getByRole('button', { name: /^People/ }).click()
  await maya.getByRole('button', { name: /language and interpreter/i }).click()
  await wait(300)
  await shot(maya, 'language')
  await maya.keyboard.press('Escape')
  await maya.getByRole('button', { name: /^People/ }).click()
  await maya.getByRole('button', { name: 'Host controls' }).click()
  const row = maya.locator('.stage .tile', { hasText: 'Lucía' })
  await row.hover()
  await row.getByRole('button', { name: 'Actions for Lucía' }).click()
  await maya.getByRole('menuitem', { name: 'Put in front for everyone' }).click()
  await wait(5500)
  await row.hover()
  await row.getByRole('button', { name: 'Actions for Lucía' }).click()
  await wait(300)
  await shot(maya, 'host')
} finally {
  await browser.close()
  server.kill()
  adapter.close()
  adapter.clients.forEach((c) => c.terminate())
  texts.close()
}
