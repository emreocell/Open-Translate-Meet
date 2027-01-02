import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Call } from './call.svelte'
import { headerName, problemFrom, problemOf, sizeText } from './files'
import { Files } from './files.svelte'
import type { Chat, ClientMessage } from './protocol'

const MB = 1 << 20
const file = (name: string, size = 5, type = '') => new File(['a'.repeat(size)], name, { type })

describe('what can be chosen', () => {
  it('is checked before anything is sent', () => {
    expect(problemOf(file('plan.pdf'), MB)).toBe(null)
    expect(problemOf(file('Plan.PDF'), MB)).toBe(null)
    expect(problemOf(file('plan.pdf.exe'), MB)).toBe('kind')
    expect(problemOf(file('plan'), MB)).toBe('kind')
    expect(problemOf(file('drawing.svg', 5, 'image/svg+xml'), MB)).toBe('kind')
    expect(problemOf(file('plan.pdf', 0), MB)).toBe('empty')
    expect(problemOf(file('plan.pdf', 11), 10)).toBe('tooLarge')
    // These become smaller on the way, and can be of a kind that nobody else can show.
    expect(problemOf(file('photo.heic', 11, 'image/heic'), 10)).toBe(null)
    expect(problemOf(file('cat.gif', 11, 'image/gif'), 10)).toBe('tooLarge')
  })

  it('has a name that fits into a header', () => {
    expect(headerName('Kış "1".pdf')).toBe('K%C4%B1%C5%9F%20%221%22.pdf')
    expect(headerName('\ud800.pdf')).toBe('_.pdf')
    expect(headerName('😀'.repeat(300) + '.pdf')).toMatch(/%80\.pdf$/)
  })

  it('has a size people can read', () => {
    expect(sizeText(10 * MB, 'en')).toBe('10 MB')
    expect(sizeText(1.25 * MB, 'de')).toBe('1,3 MB')
    expect(sizeText(2560 * MB, 'en')).toBe('2.5 GB')
    expect(sizeText(3, 'en')).toBe('1 kB')
  })

  it('has a reason for every answer', () => {
    expect(problemFrom('macros')).toBe('macros')
    for (const other of ['notHere', undefined, {}]) expect(problemFrom(other)).toBe('offline')
  })
})

/** Uploads that end when the test says so */
class Request {
  static all: Request[] = []
  static get last() {
    return Request.all.at(-1)!
  }
  url = ''
  headers: Record<string, string> = {}
  status = 0
  response: unknown = null
  upload: { onprogress?: (event: object) => void } = {}
  onload = () => {}
  onerror = () => {}
  onabort = () => {}
  open(_: string, url: string) {
    this.url = url
    Request.all.push(this)
  }
  setRequestHeader(name: string, value: string) {
    this.headers[name] = value
  }
  send() {}
  abort() {
    this.onabort()
  }
  answers(status: number, response: unknown) {
    Object.assign(this, { status, response })
    this.onload()
  }
}

describe('sending files', () => {
  let call: {
    status: string
    pass: string
    chat: Chat[]
    sent: ClientMessage[]
  }
  let files: Files
  const wait = (ms = 200) => vi.advanceTimersByTimeAsync(ms)
  const arrives = (id: string) => call.chat.push({ id: 1, file: { id } } as Chat)
  const states = () => files.items.map((i) => i.problem ?? i.state)

  beforeEach(() => {
    vi.useFakeTimers()
    vi.stubGlobal('XMLHttpRequest', Request)
    Request.all = []
    call = { status: 'live', pass: 'one', chat: [], sent: [] }
    const rest = {
      room: { id: 'abc-defg-hij' },
      features: { files: 10 * MB },
      send: (message: ClientMessage) => (call.sent.push(message), true),
    }
    files = new Files(Object.assign(call, rest) as unknown as Call)
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('goes one after the other, and the text goes with the first', async () => {
    files.choose([file('a.txt'), file('b.exe'), file('c.txt')])
    expect(files.refused).toEqual([{ name: 'b.exe', problem: 'kind' }])
    files.post('Look')
    await wait()
    expect(Request.all).toHaveLength(1)
    const { url, headers } = Request.last
    expect(url).toBe('/api/rooms/abc-defg-hij/files')
    expect(headers).toMatchObject({ authorization: 'Bearer one', 'x-file-name': 'a.txt' })
    Request.last.upload.onprogress!({ loaded: 1, total: 4 })
    expect(files.items[0]!.done).toBe(0.25)
    Request.last.answers(201, { id: 'A' })
    await wait()
    expect(states()).toEqual(['sending', 'waiting'])
    arrives('A')
    // Shown once, as the message
    expect(files.outgoing.map((i) => i.source.name)).toEqual(['c.txt'])
    await wait()
    Request.last.answers(201, { id: 'C' })
    arrives('C')
    await wait()
    expect(call.sent).toEqual([
      { type: 'chat', text: 'Look', file: 'A' },
      { type: 'chat', text: '', file: 'C' },
    ])
    expect(files.items).toEqual([])
  })

  it('waits for a broken line, and starts again when the seat is another one', async () => {
    files.choose([file('a.txt')])
    files.post('')
    await wait()
    call.status = 'reconnecting'
    Request.last.onerror()
    await wait(5000)
    expect(Request.all).toHaveLength(1)
    Object.assign(call, { status: 'live', pass: 'two' })
    await wait()
    expect(Request.last.headers.authorization).toBe('Bearer two')
    // The server started again before the message came. It knows nothing of the file.
    Request.last.answers(201, { id: 'A' })
    await wait(11_000)
    expect(Request.all).toHaveLength(3)
    Request.last.answers(201, { id: 'B' })
    arrives('B')
    await wait()
    expect(files.items).toEqual([])
  })

  it('says why it did not work, and tries again when asked', async () => {
    files.choose([file('a.txt')])
    files.post('Look')
    await wait()
    Request.last.answers(507, { error: 'meetingFull' })
    await wait()
    expect(states()).toEqual(['meetingFull'])
    files.retry(files.items[0]!.key)
    await wait()
    expect(states()).toEqual(['sending'])
    Request.last.answers(413, null)
    await wait()
    expect(states()).toEqual(['tooLarge'])
    expect(files.remove(files.items[0]!.key)).toBe('Look')
  })

  it('stops when it is cancelled or the meeting is over', async () => {
    files.choose([file('a.txt'), file('b.txt')])
    files.post('Look')
    await wait()
    expect(files.remove(files.items[0]!.key)).toBe('Look')
    await wait()
    expect(Request.last.headers['x-file-name']).toBe('b.txt')
    files.stop()
    await wait(60_000)
    expect([files.items, Request.all.length, call.sent]).toEqual([[], 2, []])
  })

  it('takes no more than ten at a time', () => {
    files.choose(Array.from({ length: 12 }, (_, i) => file(`${i}.txt`)))
    expect(files.drafts).toHaveLength(10)
    expect(files.refused.map((r) => r.problem)).toEqual(['tooMany', 'tooMany'])
  })
})
