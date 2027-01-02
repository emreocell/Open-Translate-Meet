import { createServer } from 'node:http'
import { expect, test } from './fixtures'

test('a meeting runs inside another site and reports back', async ({ page, baseURL }) => {
  const port = Number(new URL(baseURL!).port) + 3
  const created = await page.request.post('/api/rooms', { data: { name: 'Support' } })
  const { id } = await created.json()
  const html = `<!doctype html><script src="${baseURL}/embed.js"></script>
        <translate-meeting room="${id}" name="Ada" lang="tr"></translate-meeting>
        <script>
          window.events = []
          const meeting = document.querySelector('translate-meeting')
          for (const name of ['joined', 'left'])
            meeting.addEventListener(name, (e) => events.push([name, e.detail]))
        </script>`
  const site = createServer((_, response) => {
    response.setHeader('content-type', 'text/html')
    response.end(html)
  }).listen(port)
  await page.goto(`http://localhost:${port}/`)
  const meeting = page.frameLocator('iframe')
  await expect(meeting.getByLabel('Your name')).toHaveValue('Ada')
  await expect(meeting.getByLabel('Your language')).toHaveText('Türkçe')
  await meeting.getByRole('button', { name: 'Join now' }).click()
  await expect(meeting.getByText('You are the first one here.')).toBeVisible()
  // A reload of the site around it leads back into the meeting, and is reported, too.
  await page.reload()
  await meeting.getByRole('button', { name: 'Leave' }).click()
  await expect
    .poll(() => page.evaluate(() => (window as any).events))
    .toEqual([
      ['joined', { room: id }],
      ['left', { reason: 'left' }],
    ])
  site.close()
})
