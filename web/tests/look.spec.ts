import { expect, test, visitor, type Page } from './fixtures'

/** A camera whose left half is red and whose right half is blue, so a mirrored picture shows. */
function paintedCamera() {
  const devices = navigator.mediaDevices
  const real = devices.getUserMedia.bind(devices)
  devices.getUserMedia = async (wanted = {}) => {
    if (!wanted.video) return real(wanted)
    const tracks = wanted.audio ? (await real({ audio: wanted.audio })).getTracks() : []
    const canvas = Object.assign(document.createElement('canvas'), { width: 1920, height: 1080 })
    const paint = canvas.getContext('2d')!
    setInterval(() => {
      paint.fillStyle = 'rgb(220 20 20)'
      paint.fillRect(0, 0, 960, 1080)
      paint.fillStyle = 'rgb(20 20 220)'
      paint.fillRect(960, 0, 960, 1080)
    }, 40)
    return new MediaStream([...tracks, ...canvas.captureStream(25).getTracks()])
  }
}

/** An assistant that joins over MCP, with a key somebody made in the app. */
class Assistant {
  #session = ''
  #agent = ''
  constructor(
    readonly url: string,
    readonly key: string,
  ) {}

  async #post(body: object) {
    const answer = await fetch(this.url, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        accept: 'application/json, text/event-stream',
        authorization: `Bearer ${this.key}`,
        ...(this.#session && { 'mcp-session-id': this.#session }),
      },
      body: JSON.stringify({ jsonrpc: '2.0', ...body }),
    })
    this.#session ||= answer.headers.get('mcp-session-id') ?? ''
    const text = await answer.text()
    const lines = text.split('\n').map((l) => l.replace(/^data:/, '').trim())
    return lines.flatMap((l) => (l.startsWith('{') ? [JSON.parse(l)] : [])).at(-1)
  }

  async call(name: string, more: object = {}) {
    const params = { name, arguments: { ...(this.#agent && { agent_id: this.#agent }), ...more } }
    const { result } = await this.#post({ id: 1, method: 'tools/call', params })
    return result
  }

  async join(room: string, name: string) {
    const clientInfo = { name: 'test', version: '1' }
    const params = { protocolVersion: '2025-06-18', capabilities: {}, clientInfo }
    await this.#post({ id: 0, method: 'initialize', params })
    await this.#post({ method: 'notifications/initialized' })
    const joined = await this.call('join_meeting', { meeting_id: room, name })
    this.#agent = joined.structuredContent.agent_id
  }

  /** The picture, or the text of the refusal. */
  async look(more: object = {}): Promise<{ text: string; image?: string }> {
    const { content } = await this.call('look', more)
    return { text: content[0].text, image: content[1]?.data }
  }
}

async function start(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Start a meeting' }).click()
  await page.waitForURL(/\/r\//)
  const url = page.url()
  await page.getByLabel('Your name').fill('Ada')
  await page.getByRole('button', { name: 'Join now' }).click()
  await page.getByRole('button', { name: 'Invite an AI' }).first().click()
  const dialog = page.getByRole('dialog', { name: 'Invite' })
  await dialog.getByRole('button', { name: 'Create a key' }).click()
  const command = dialog.getByText('claude mcp add')
  await expect(command).toBeVisible()
  const key = /Bearer (otm_[^"\s]+)/.exec((await command.textContent())!)![1]!
  await page.keyboard.press('Escape')
  const claude = new Assistant(new URL('/mcp', url).href, key)
  await claude.join(new URL(url).pathname.split('/').pop()!, 'Claude')
  await expect(page.locator('.tile', { hasText: 'Claude' })).toBeVisible()
  return { url, claude }
}

/** Size of a JPEG and the colors at a quarter and at three quarters of its width. */
const decode = (page: Page, image: string) =>
  page.evaluate(async (data) => {
    const picture = new Image()
    picture.src = `data:image/jpeg;base64,${data}`
    await picture.decode()
    const { naturalWidth: width, naturalHeight: height } = picture
    const canvas = Object.assign(document.createElement('canvas'), { width, height })
    const paint = canvas.getContext('2d')!
    paint.drawImage(picture, 0, 0)
    const at = (part: number) => [...paint.getImageData(width * part, height / 2, 1, 1).data]
    return { width, height, left: at(0.25), right: at(0.75) }
  }, image)

test('an AI sees one picture, when the person allows it', async ({ browser, page }) => {
  await page.addInitScript(paintedCamera)
  const { url, claude } = await start(page)
  const bora = await visitor(browser)
  await bora.goto(url)
  await bora.getByLabel('Your name').fill('Bora')
  await bora.getByRole('button', { name: 'Camera', exact: true }).click()
  await bora.getByRole('button', { name: 'Join now' }).click()
  await expect(page.locator('.tile', { hasText: 'Bora' })).toBeVisible()
  const card = page.getByRole('alertdialog')

  await test.step('nothing leaves before the answer, and no means no', async () => {
    const look = claude.look()
    await expect(card).toContainText('Claude asks to see one picture of your camera')
    await expect
      .poll(() => card.locator('video').evaluate((v: HTMLVideoElement) => v.videoWidth))
      .toBe(1920)
    await expect(bora.getByRole('alertdialog')).toHaveCount(0)
    await card.getByRole('button', { name: 'No', exact: true }).click()
    expect((await look).text).toContain('Ada said no')
    await expect(card).toHaveCount(0)
  })

  await test.step('one yes gives one upright picture, which everybody hears of', async () => {
    await page.waitForTimeout(2000)
    const look = claude.look()
    await card.getByRole('button', { name: 'Allow once' }).click()
    const { text, image } = await look
    expect(text).toMatch(/^Camera of Ada, \d\d:\d\d:\d\d UTC$/)
    const seen = await decode(page, image!)
    expect([seen.width, seen.height]).toEqual([1280, 720])
    expect(seen.left[0]).toBeGreaterThan(190)
    expect(seen.left[2]).toBeLessThan(60)
    expect(seen.right[2]).toBeGreaterThan(190)
    expect(seen.right[0]).toBeLessThan(60)
    await expect(bora.getByText('Claude looked at Ada’s camera')).toBeVisible()
    await expect(page.locator('.tile.mine').getByText('Picture taken')).toBeVisible()
    await expect(page.getByText('Claude got one picture of your camera')).toBeVisible()
  })

  await test.step('in this meeting it just works, until it is taken back', async () => {
    const may = page.getByRole('button', { name: 'Who may look without asking' })
    await expect(may).toHaveCount(0)
    await page.waitForTimeout(2000)
    const look = claude.look()
    await card.getByRole('button', { name: 'Allow in this meeting' }).click()
    expect((await look).image).toBeTruthy()
    await page.waitForTimeout(2000)
    expect((await claude.look()).image).toBeTruthy()
    await expect(card).toHaveCount(0)
    await may.click()
    await page.getByRole('menuitem', { name: /Claude/ }).click()
    await expect(may).toHaveCount(0)
    await page.waitForTimeout(2000)
    const again = claude.look()
    await expect(card).toBeVisible()
    // The question goes away with the picture it is about.
    await page.locator('footer').getByRole('button', { name: 'Camera', exact: true }).click()
    expect((await again).text).toContain('camera is off')
    await expect(card).toHaveCount(0)
  })
})

test('a busy shared screen still fits, and the mini window asks too', async ({ page }) => {
  const { claude } = await start(page)
  expect((await claude.look({ screen: true })).text).toContain('nobody is sharing')
  // Noise is the hardest picture to make small.
  await page.evaluate(() => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 3136, height: 1764 })
    const paint = canvas.getContext('2d')!
    const noise = paint.createImageData(3136, 1764)
    for (let i = 0; i < noise.data.length; i++)
      noise.data[i] = i % 4 === 3 ? 255 : Math.random() * 256
    const draw = () => paint.putImageData(noise, 0, 0)
    draw()
    setInterval(draw, 500)
    navigator.mediaDevices.getDisplayMedia = async () => canvas.captureStream(2)
  })
  await page.getByRole('button', { name: 'Share screen' }).click()
  await expect(page.locator('.focus')).toContainText('Screen of Ada')

  const floats = await page.evaluate(() => 'documentPictureInPicture' in window)
  test.skip(!floats, 'No mini window in this browser')
  const opening = page.context().waitForEvent('page')
  await page.getByRole('button', { name: 'Mini window' }).click()
  const mini = await opening
  const look = claude.look({ screen: true })
  const card = mini.getByRole('alertdialog')
  await expect(card).toContainText('one picture of your screen')
  await card.getByRole('button', { name: 'Allow once' }).click()
  const { text, image } = await look
  expect(text).toContain('Screen of Ada')
  expect((image!.length * 3) / 4).toBeLessThanOrEqual(600 * 1024)
  const { width, height } = await decode(page, image!)
  expect(width).toBeLessThanOrEqual(1568)
  expect(width).toBeGreaterThanOrEqual(784)
  expect(width / height).toBeCloseTo(16 / 9, 1)
})
