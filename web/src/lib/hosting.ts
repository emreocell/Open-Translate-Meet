import type { ClientMessage, PeerId, Person, Spot } from './protocol'

/** Everything a menu about somebody can offer. `remove` and `rename` open a dialog first. */
export type Action =
  | 'mute'
  | 'askMic'
  | 'stopCamera'
  | 'askCamera'
  | 'stopScreen'
  | 'silence'
  | 'unsilence'
  | 'spotlightCamera'
  | 'spotlightScreen'
  | 'spotlightOff'
  | 'lowerHand'
  | 'promote'
  | 'demote'
  | 'rename'
  | 'remove'

export const manages = (person: Pick<Person, 'role'>) =>
  person.role === 'host' || person.role === 'cohost'

/**
 * What `me` can do about somebody right now, in groups. The server checks all of it again.
 * `screen` narrows it to one picture: true for a shared screen, false for a camera.
 */
export function actionsFor(view: {
  me: Person | undefined
  person: Person
  spotlight: Spot | null
  screen?: boolean | undefined
}): Action[][] {
  const { me, person, spotlight, screen } = view
  if (!me) return []
  const mine = me.id === person.id
  const host = manages(me)
  // Co-hosts help the host, so they cannot act against one.
  const over = host && !mine && (me.role === 'host' || person.role !== 'host')
  const ai = person.role === 'agent'
  const here = !person.away

  const devices: Action[] = []
  if (over && ai) devices.push(person.silenced ? 'unsilence' : 'silence')
  if (over && !ai && here) {
    if (!screen) {
      devices.push(person.mic ? 'mute' : 'askMic', person.camera ? 'stopCamera' : 'askCamera')
    }
    if (screen !== false && person.screen) devices.push('stopScreen')
  }

  const front: Action[] = []
  const put = (isScreen: boolean, action: Action) => {
    const there = spotlight?.id === person.id && spotlight.screen === isScreen
    if (host && here) front.push(there ? 'spotlightOff' : action)
  }
  if (!screen) put(false, 'spotlightCamera')
  if (screen !== false && person.screen) put(true, 'spotlightScreen')
  if (over && person.hand && !screen) front.push('lowerHand')

  const role: Action[] = []
  if (mine && !screen) role.push('rename')
  if (me.role === 'host' && !screen) {
    if (person.role === 'guest') role.push('promote')
    if (person.role === 'cohost') role.push('demote')
  }

  return [devices, front, role, over ? (['remove'] as Action[]) : []].filter((g) => g.length)
}

/** The message for an action, or nothing when it needs a dialog. */
export function messageFor(action: Action, { id }: Pick<Person, 'id'>): ClientMessage | null {
  switch (action) {
    case 'mute':
    case 'silence':
      return { type: 'stop', id, what: 'mic' }
    case 'stopCamera':
      return { type: 'stop', id, what: 'camera' }
    case 'stopScreen':
      return { type: 'stop', id, what: 'screen' }
    case 'askMic':
      return { type: 'ask', id, what: 'mic' }
    case 'askCamera':
      return { type: 'ask', id, what: 'camera' }
    case 'unsilence':
      return { type: 'unsilence', id }
    case 'spotlightCamera':
      return { type: 'spotlight', at: { id, screen: false } }
    case 'spotlightScreen':
      return { type: 'spotlight', at: { id, screen: true } }
    case 'spotlightOff':
      return { type: 'spotlight', at: null }
    case 'lowerHand':
      return { type: 'lowerHand', id }
    case 'promote':
      return { type: 'promote', id, on: true }
    case 'demote':
      return { type: 'promote', id, on: false }
    case 'rename':
    case 'remove':
      return null
  }
}

const raised = (people: Person[]) =>
  people.filter((p) => p.hand).toSorted((a, b) => (a.handAt ?? 0) - (b.handAt ?? 0))

/** Whose turn it is: 1 for the hand that has been up the longest. */
export const places = (people: Person[]) =>
  new Map<PeerId, number>(raised(people).map((p, i) => [p.id, i + 1]))

/** Raised hands first, then whoever runs the meeting, then the others in the order they came. */
export function inOrder(people: Person[]): Person[] {
  const quiet = people.filter((p) => !p.hand)
  const of = (role: Person['role']) => quiet.filter((p) => p.role === role)
  return [...raised(people), ...of('host'), ...of('cohost'), ...quiet.filter((p) => !manages(p))]
}

/** Who could take over when `me` leaves. Nobody has to while another host is there. */
export function heirs(people: Person[], me: PeerId): Person[] {
  const others = people.filter((p) => p.id !== me && !p.away)
  return others.some(manages) ? [] : others.filter((p) => p.role === 'guest')
}
