import type { PeerId, Person, Spot } from './protocol'

/** How somebody likes to see the others on this device */
export type View = 'auto' | 'grid' | 'speaker'
export const VIEWS: View[] = ['auto', 'grid', 'speaker']

/** A picture in front, and what put it there */
export interface Front extends Spot {
  why: 'own' | 'host' | 'screen' | 'speaker'
}

export interface Picture extends Spot {
  person: Person
}

/** Everything that decides which picture is large. */
export interface Situation {
  pictures: Picture[]
  me: PeerId
  /** What this person tapped */
  own: Spot | null
  /** What a host put in front for everybody */
  spotlight: Spot | null
  /** Who shares a screen, the newest last */
  sharing: PeerId[]
  view: View
  /** Who has the floor, see `follow` in mini.ts */
  floor: PeerId | null
}

export const keyOf = ({ id, screen }: Spot) => `${id}${screen ? ':screen' : ''}`
export const same = (a: Spot | null, b: Spot | null) => !!a && !!b && keyOf(a) === keyOf(b)

/** All cameras and screens. The own camera can be left out, but not when nothing else is there. */
export function pictures(people: Person[], me: PeerId, hidden: boolean): Picture[] {
  return people.flatMap((person) => {
    const camera = { id: person.id, screen: false, person }
    const own = person.id === me && hidden && people.length > 1
    return [
      ...(person.screen ? [{ id: person.id, screen: true, person }] : []),
      ...(own ? [] : [camera]),
    ]
  })
}

/** Who shares a screen, in the order they began. */
export function sharingOrder(before: PeerId[], people: Person[]): PeerId[] {
  const now = people.filter((p) => p.screen).map((p) => p.id)
  return [...before.filter((id) => now.includes(id)), ...now.filter((id) => !before.includes(id))]
}

const shows = (now: Situation, spot: Spot | null): spot is Spot =>
  now.pictures.some((p) => same(p, spot))

/** The own choice comes first, then the host's, then the newest shared screen, then the speaker. */
export function front(now: Situation): Front | null {
  const { own, spotlight, sharing, me } = now
  if (shows(now, own)) return { id: own.id, screen: own.screen, why: 'own' }
  if (shows(now, spotlight)) return { id: spotlight.id, screen: spotlight.screen, why: 'host' }
  // The own screen shows this very window, so any other goes first.
  const screens = sharing.map((id) => ({ id, screen: true })).filter((s) => shows(now, s))
  const screen = screens.findLast((s) => s.id !== me) ?? screens.at(-1)
  if (screen) return { ...screen, why: 'screen' }
  const others = now.pictures.filter((p) => p.id !== me)
  if (now.view !== 'speaker' || others.length < 2) return null
  const speaker =
    others.find((p) => p.id === now.floor) ?? others.find((p) => p.person.camera) ?? others[0]!
  return { id: speaker.id, screen: false, why: 'speaker' }
}

/** Two people talk face to face: one picture is large, and the other sits in its corner. */
export function isDuo(now: Situation): boolean {
  const { pictures, me, view } = now
  const others = pictures.filter((p) => p.id !== me)
  if (others.length !== 1 || pictures.some((p) => p.screen)) return false
  return pictures.length === 1 || view !== 'grid' || front(now) !== null
}

/** The own choice after somebody tapped a picture. Null leaves it to the host and the view. */
export function choose(now: Situation, tapped: Spot): Spot | null {
  const natural = front({ ...now, own: null })
  if (isDuo(now)) {
    const large = front(now) ?? now.pictures.find((p) => p.id !== now.me)!
    const small = now.pictures.find((p) => !same(p, large))
    const usual = natural ?? now.pictures.find((p) => p.id !== now.me)!
    return !small || same(small, usual) ? null : { id: small.id, screen: small.screen }
  }
  if (same(now.own, tapped)) return null
  // Whoever speaks may change in a second, so choosing the speaker means this person.
  if (natural && natural.why !== 'speaker' && same(natural, tapped)) return null
  return { id: tapped.id, screen: tapped.screen }
}

/**
 * The own choice after something changed in the room. A host who puts a picture in front means now,
 * so a new spotlight replaces an older choice. Whoever chooses again afterwards keeps that.
 */
export function afterChange(now: Situation, spotlightBefore: Spot | null): Spot | null {
  if (!shows(now, now.own)) return null
  const isNew = now.spotlight && !same(now.spotlight, spotlightBefore)
  return isNew ? null : now.own
}
