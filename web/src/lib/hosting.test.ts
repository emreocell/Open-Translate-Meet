import { describe, expect, it } from 'vitest'
import { actionsFor, heirs, inOrder, messageFor, places } from './hosting'
import type { Person, Role } from './protocol'

const person = (id: number, role: Role, over: Partial<Person> = {}): Person => ({
  id,
  name: `P${id}`,
  role,
  lang: 'en',
  spoken: 'en',
  mic: true,
  camera: true,
  screen: false,
  recording: false,
  hand: false,
  handAt: null,
  silenced: false,
  weak: false,
  may: { mic: true, camera: true, screen: true, chat: true, files: true },
  away: false,
  ...over,
})

const host = person(1, 'host')
const cohost = person(2, 'cohost')
const guest = person(3, 'guest')
const ai = person(4, 'agent')
const flat = (me: Person, whom: Person, more: { screen?: boolean } = {}) =>
  actionsFor({ me, person: whom, spotlight: null, ...more }).flat()

describe('what somebody may do about others', () => {
  it('gives guests nothing but their own name', () => {
    expect(flat(guest, host)).toEqual([])
    expect(flat(guest, ai)).toEqual([])
    expect(flat(guest, guest)).toEqual(['rename'])
  })

  it('gives hosts everything that fits the moment', () => {
    expect(flat(host, guest)).toEqual([
      'mute',
      'stopCamera',
      'spotlightCamera',
      'promote',
      'remove',
    ])
    const quiet = person(3, 'guest', { mic: false, camera: false, screen: true, hand: true })
    expect(flat(host, quiet)).toEqual([
      'askMic',
      'askCamera',
      'stopScreen',
      'spotlightCamera',
      'spotlightScreen',
      'lowerHand',
      'promote',
      'remove',
    ])
    expect(flat(host, cohost)).toContain('demote')
  })

  it('keeps co-hosts away from hosts and from choosing co-hosts', () => {
    expect(flat(cohost, host)).toEqual(['spotlightCamera'])
    expect(flat(cohost, guest)).toContain('remove')
    expect(flat(cohost, guest)).not.toContain('promote')
    expect(flat(cohost, person(5, 'cohost'))).not.toContain('demote')
  })

  it('silences an AI, and cannot ask it for anything', () => {
    expect(flat(host, ai)).toEqual(['silence', 'spotlightCamera', 'remove'])
    expect(flat(host, person(4, 'agent', { silenced: true }))[0]).toBe('unsilence')
  })

  it('says how to undo the spotlight, for the very picture that has it', () => {
    const sharing = person(3, 'guest', { screen: true })
    const at = { id: 3, screen: true }
    const all = actionsFor({ me: host, person: sharing, spotlight: at }).flat()
    expect(all).toContain('spotlightCamera')
    expect(all).toContain('spotlightOff')
    expect(all).not.toContain('spotlightScreen')
  })

  it('shows on a shared screen only what belongs to it', () => {
    const sharing = person(3, 'guest', { screen: true, hand: true })
    expect(flat(host, sharing, { screen: true })).toEqual([
      'stopScreen',
      'spotlightScreen',
      'remove',
    ])
    expect(flat(sharing, sharing, { screen: true })).toEqual([])
  })

  it('does not ask people whose connection is gone', () => {
    const away = person(3, 'guest', { away: true, mic: false, camera: false })
    expect(flat(host, away)).toEqual(['promote', 'remove'])
  })

  it('keeps what is dangerous in a group of its own', () => {
    expect(actionsFor({ me: host, person: guest, spotlight: null }).at(-1)).toEqual(['remove'])
  })
})

describe('the list of people', () => {
  const first = person(5, 'guest', { hand: true, handAt: 100 })
  const second = person(6, 'agent', { hand: true, handAt: 200 })

  it('starts with the oldest hand, then hosts, then the others as they came', () => {
    const all = [guest, second, cohost, host, first]
    expect(inOrder(all).map((p) => p.id)).toEqual([5, 6, 1, 2, 3])
    expect([...places(all)]).toEqual([
      [5, 1],
      [6, 2],
    ])
  })

  it('offers everyone who can take over', () => {
    const away = person(7, 'guest', { away: true })
    expect(heirs([host, guest, ai, away], 1).map((p) => p.id)).toEqual([3])
    // Somebody else can already let people in.
    expect(heirs([host, cohost, guest], 1)).toEqual([])
  })
})

it('names one person in every message', () => {
  expect(messageFor('mute', guest)).toEqual({ type: 'stop', id: 3, what: 'mic' })
  expect(messageFor('silence', ai)).toEqual({ type: 'stop', id: 4, what: 'mic' })
  expect(messageFor('spotlightScreen', guest)).toEqual({
    type: 'spotlight',
    at: { id: 3, screen: true },
  })
  expect(messageFor('spotlightOff', guest)).toEqual({ type: 'spotlight', at: null })
  // These ask first.
  expect(messageFor('remove', guest)).toBeNull()
  expect(messageFor('rename', guest)).toBeNull()
})
