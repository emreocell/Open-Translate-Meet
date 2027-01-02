import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Call, type CallEvent } from './call.svelte'
import type { Media } from './media.svelte'
import type { Chat, Line, Person, RoomInfo } from './protocol'

const may = { mic: true, camera: true, screen: true, chat: true, files: true }
const person = (id: number, over: Partial<Person> = {}): Person => ({
  id,
  name: `Person ${id}`,
  role: 'guest',
  lang: 'en',
  spoken: 'en',
  mic: false,
  camera: false,
  screen: false,
  recording: false,
  hand: false,
  handAt: null,
  silenced: false,
  weak: false,
  may,
  away: false,
  ...over,
})
const line = (id: number, at = id * 1000): Line => ({
  id,
  speaker: 2,
  name: 'Bora',
  at,
  until: at + 500,
  text: `line ${id} at ${at}`,
  lang: 'en',
  translations: {},
  done: true,
})
const chat = (id: number, from: number, at = id * 1000): Chat => ({
  id,
  from,
  name: `Person ${from}`,
  at,
  text: `chat ${id} at ${at}`,
  lang: 'en',
  translations: {},
})
const features = { speech: true, transcripts: true, text: true, files: 0 }
const info = { id: 'abc-defg-hij', name: 'One', spotlight: null, allowed: may } as RoomInfo

class FakeSocket {
  static OPEN = 1
  static all: FakeSocket[] = []
  readyState = 0
  sent: any[] = []
  onopen = () => {}
  onmessage = (_: { data: string }) => {}
  onclose = () => {}
  constructor(readonly url: string) {
    FakeSocket.all.push(this)
  }
  send(text: string) {
    this.sent.push(JSON.parse(text))
  }
  close() {
    this.readyState = 3
  }
  open() {
    this.readyState = 1
    this.onopen()
  }
  drop() {
    this.readyState = 3
    this.onclose()
  }
  says(message: object) {
    this.onmessage({ data: JSON.stringify(message) })
  }
}
const socket = () => FakeSocket.all.at(-1)!

const hello = { name: 'Ada', lang: 'en', interpret: true, captions: true, hostKey: 'secret' }

function setup() {
  const media = {
    micOn: true,
    cameraOn: true,
    mic: {},
    camera: {},
    screen: null,
    setMic: (on: boolean) => void (media.micOn = on),
    setCamera: (on: boolean) => void (media.cameraOn = on),
    stopScreen: () => {},
    onchange: () => {},
    allows: () => true,
  } as any
  const call = new Call(media as Media)
  const events: CallEvent[] = []
  call.onevent = (e) => events.push(e)
  const welcome = (over: object = {}) =>
    socket().says({
      type: 'welcome',
      id: 1,
      resume: 'seat-1',
      room: info,
      people: [person(1, { mic: true, camera: true }), person(2)],
      lines: [],
      chat: [],
      features,
      knocking: [],
      blocked: [],
      glossary: '',
      ...over,
    })
  const join = (room = 'abc-defg-hij', over: object = {}) => {
    call.join(room, { ...hello })
    socket().open()
    welcome(over)
  }
  /** The line drops and comes back after a moment */
  const again = (over: object = {}) => {
    socket().drop()
    vi.advanceTimersByTime(600)
    socket().open()
    welcome(over)
  }
  return { call, media, events, welcome, join, again }
}

beforeEach(() => {
  vi.useFakeTimers()
  FakeSocket.all = []
  vi.stubGlobal('window', globalThis)
  vi.stubGlobal('location', { protocol: 'http:', host: 'localhost' })
  vi.stubGlobal('WebSocket', FakeSocket)
  vi.stubGlobal(
    'RTCPeerConnection',
    class {
      close() {}
    },
  )
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const texts = (list: { text: string }[]) => list.map((i) => i.text)
const unique = (list: { id: number }[]) => new Set(list.map((i) => i.id)).size === list.length

describe('the transcript and the chat after a lost connection', () => {
  it('keep what the server no longer sends, and take its word for the rest', () => {
    const { call, join, again } = setup()
    join(undefined, { lines: [1, 2, 3, 4].map((n) => line(n)), chat: [chat(5, 2), chat(6, 1)] })
    const better = { ...line(4), text: 'corrected' }
    again({ lines: [line(3), better, line(7)], chat: [chat(6, 1)] })
    expect(texts(call.lines)).toEqual([
      ...texts([line(1), line(2), line(3)]),
      'corrected',
      line(7).text,
    ])
    expect(call.chat.map((c) => c.id)).toEqual([5, 6])
  })

  it('leave out messages that were deleted meanwhile', () => {
    const { call, join, again } = setup()
    join(undefined, { chat: [chat(1, 2), chat(2, 2), chat(3, 2)] })
    again({ chat: [chat(1, 2), chat(3, 2)] })
    expect(call.chat.map((c) => c.id)).toEqual([1, 3])
    again({ chat: [] })
    expect(call.chat).toEqual([])
  })

  it('survive a server that starts over and counts from one again', () => {
    const { call, join, again } = setup()
    join(undefined, { lines: [line(1), line(2)], chat: [chat(3, 1), chat(4, 2)] })
    again({ id: 2, resume: 'seat-2', people: [person(2), person(1)], lines: [line(1, 90_000)] })
    expect(texts(call.lines)).toEqual(texts([line(1), line(2), line(1, 90_000)]))
    socket().says({ type: 'line', ...line(1, 90_000), text: 'new words' })
    socket().says({ type: 'chat', ...chat(3, 1, 91_000) })
    expect(texts(call.lines)).toEqual([...texts([line(1), line(2)]), 'new words'])
    expect(texts(call.chat)).toEqual(texts([chat(3, 1), chat(4, 2), chat(3, 1, 91_000)]))
    expect(unique(call.lines) && unique(call.chat)).toBe(true)
    // The own message stays the own one, although that number belongs to somebody else now.
    expect(call.chat.map((c) => c.from === call.me)).toEqual([true, false, false])
    // And once more, which must not mix the two either.
    again({ id: 1, resume: 'seat-3', lines: [line(1, 180_000)] })
    expect(call.lines).toHaveLength(4)
    expect(unique(call.lines)).toBe(true)
  })

  it('are not doubled for a new seat in a meeting that went on', () => {
    const { call, join, again } = setup()
    join(undefined, { lines: [line(1), line(2)] })
    again({ id: 3, resume: 'seat-2', lines: [line(2), line(4)] })
    expect(call.lines.map((l) => l.id)).toEqual([1, 2, 4])
  })
})

describe('a new meeting in the same tab', () => {
  it('knows nothing of the one before', () => {
    const { call, join } = setup()
    const host = person(1, { role: 'host' })
    join(undefined, { people: [host, person(2)], lines: [line(1)], chat: [chat(2, 2)] })
    socket().says({ type: 'notes', text: '# Secret', error: null })
    socket().says({ type: 'agentKey', key: 'key-of-one' })
    call.leave()
    // Still there to save.
    expect(call.lines).toHaveLength(1)

    call.join('xyz-defg-hij', { ...hello })
    expect(call.lines).toEqual([])
    expect(call.chat).toEqual([])
    expect(call.notes).toMatchObject({ busy: false, text: null, error: null })
    expect(call.agentKey).toBeNull()
    expect(call.people).toEqual([])
    expect(call.room).toBeNull()
  })

  it('keeps what helps when it is the same meeting again', () => {
    const { call, join } = setup()
    join(undefined, { lines: [line(1), line(2)] })
    socket().says({ type: 'notes', text: 'Agreed on Monday', error: null })
    call.leave()
    join(undefined, { id: 3, resume: 'seat-2', lines: [line(2), line(3)] })
    expect(call.lines.map((l) => l.id)).toEqual([1, 2, 3])
    expect(call.notes.text).toBe('Agreed on Monday')
  })
})

describe('coming back after a lost connection', () => {
  it('believes that a host muted somebody only in the same seat', () => {
    const { media, events, join, again } = setup()
    join()
    // A restarted server knows nobody, and gives the same number to a new seat.
    again({ resume: 'seat-2', people: [person(1)] })
    expect([media.micOn, media.cameraOn]).toEqual([true, true])
    expect(events.filter((e) => e.kind === 'stopped')).toEqual([])
    socket().says({ type: 'person', ...person(1, { mic: true }) })
    again({ resume: 'seat-2', people: [person(1)] })
    expect(media.micOn).toBe(false)
    expect(events).toContainEqual({ kind: 'stopped', what: 'mic', by: null })
  })

  it('lets notes be asked for again', () => {
    const { call, join, again } = setup()
    join()
    call.askNotes()
    expect(call.notes.busy).toBe(true)
    again()
    expect(call.notes.busy).toBe(false)
  })

  it('says what it could not send', () => {
    const { call, events, join } = setup()
    join()
    expect(call.send({ type: 'chat', text: 'Hi' })).toBe(true)
    socket().drop()
    expect(call.send({ type: 'chat', text: 'Hi' })).toBe(false)
    call.askNotes()
    expect(call.notes.busy).toBe(false)
    call.act('mute', person(2))
    expect(events).toEqual([])
  })

  it('goes on waiting at the door, however often the line drops', () => {
    const { call } = setup()
    call.join('abc-defg-hij', { ...hello })
    socket().open()
    for (let i = 0; i < 4; i++) {
      socket().says({ type: 'waiting', attended: true })
      for (let s = 0; s < 130; s += 10) {
        vi.advanceTimersByTime(10_000)
        socket().says({ type: 'pong' })
      }
      socket().drop()
      expect(call.status).toBe('waiting')
      vi.advanceTimersByTime(600)
      socket().open()
    }
    expect(call.status).toBe('waiting')
  })
})

describe('a page that goes away', () => {
  it('says so, but only from a seat', () => {
    const { call, join } = setup()
    call.join('abc-defg-hij', { ...hello })
    socket().open()
    call.away()
    join()
    call.away()
    const sent = FakeSocket.all.flatMap((s) => s.sent.map((m) => m.type))
    expect(sent.filter((type) => type === 'away')).toHaveLength(1)
  })

  it('takes its seat again when the browser brings it back as it was', () => {
    const { call, join, welcome } = setup()
    join()
    call.away()
    const old = socket()
    call.revive()
    expect(old.readyState).toBe(3)
    expect(call.status).toBe('reconnecting')
    socket().open()
    expect(socket().sent[0]).toMatchObject({ type: 'join', resume: 'seat-1' })
    welcome()
    expect(call.status).toBe('live')
    call.leave()
    call.revive()
    expect(call.status).toBe('over')
  })
})

describe('a page that was loaded again', () => {
  it('sits down in the same seat, with nothing secret kept', () => {
    const first = setup()
    expect(first.call.seat).toBeNull()
    first.join()
    const { seat } = first.call
    expect(seat).toEqual({
      resume: 'seat-1',
      hello: { name: 'Ada', lang: 'en', interpret: true, captions: true },
      had: { mic: true, camera: true, screen: false },
    })

    const { call, media, events, welcome } = setup()
    call.join('abc-defg-hij', seat!.hello, seat!)
    expect(call.returned).toBe(true)
    socket().open()
    expect(socket().sent[0]).toMatchObject({ type: 'join', resume: 'seat-1', name: 'Ada' })
    // A host muted them between the two pages.
    welcome({ people: [person(1, { camera: true }), person(2)] })
    expect([media.micOn, media.cameraOn]).toEqual([false, true])
    expect(events).toContainEqual({ kind: 'stopped', what: 'mic', by: null })
  })

  it('turns nothing off in a new seat, and shows no empty meeting without a server', () => {
    const { call, media, welcome } = setup()
    const seat = { resume: 'old', hello, had: { mic: true, camera: true, screen: false } }
    call.join('abc-defg-hij', hello, seat)
    socket().drop()
    expect(call.status).toBe('joining')
    vi.advanceTimersByTime(600)
    socket().open()
    welcome({ people: [person(1)] })
    expect(media.micOn).toBe(true)

    call.join('abc-defg-hij', hello, seat)
    for (let i = 0; i < 3; i++) {
      socket().drop()
      vi.advanceTimersByTime(2000)
    }
    expect([call.status, call.reason]).toEqual(['over', 'offline'])
    call.join('abc-defg-hij', hello)
    expect(call.returned).toBe(false)
  })
})
