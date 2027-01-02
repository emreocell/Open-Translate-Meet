import type { PeerId, Person } from './protocol'

/** Chrome, Edge and new versions of Firefox can keep a real page above all other windows. */
export const canFloat = typeof window !== 'undefined' && 'documentPictureInPicture' in window

/** Phones and Safari can do that with a video only. */
export const canFloatVideo =
  typeof document !== 'undefined' &&
  document.pictureInPictureEnabled === true &&
  'captureStream' in HTMLCanvasElement.prototype

/** Who has the floor, for a view with room for one. */
export interface Floor {
  id: PeerId | null
  /** When that person was last heard */
  heard: number
  /** Someone else who started to talk, and when */
  rival: PeerId | null
  since: number
}

export const NOBODY: Floor = { id: null, heard: 0, rival: null, since: 0 }

const PAUSE = 700
const TAKE_OVER = 400
const TALK_OVER = 3000

/**
 * Follows the conversation without flicker. A cough does not take the floor, a short pause does not
 * lose it, and whoever spoke last keeps it in silence.
 */
export function follow(floor: Floor, speaking: PeerId[], now: number): Floor {
  const talking = floor.id !== null && speaking.includes(floor.id)
  const heard = talking ? now : floor.heard
  const known = floor.rival !== null && speaking.includes(floor.rival)
  const rival = known ? floor.rival : (speaking.find((id) => id !== floor.id) ?? null)
  const since = known ? floor.since : now
  if (rival === null) return { ...floor, heard, rival, since }
  const spoke = now - since
  const free = floor.id === null || (now - heard >= PAUSE && spoke >= TAKE_OVER)
  if (free || spoke >= TALK_OVER) return { id: rival, heard: now, rival: null, since: now }
  return { ...floor, heard, rival, since }
}

export interface Shot {
  person: Person
  screen: boolean
}

/**
 * What the mini window shows: a shared screen with the speaker in its corner, or else the speaker.
 * The own screen is left out, since it would show itself.
 */
export function frame(
  people: Person[],
  me: PeerId,
  floor: PeerId | null,
): { main: Shot | null; corner: Person | null } {
  const others = people.filter((p) => p.id !== me)
  const speaker =
    others.find((p) => p.id === floor) ?? others.find((p) => p.camera) ?? others[0] ?? null
  const sharing = others.findLast((p) => p.screen)
  if (sharing) return { main: { person: sharing, screen: true }, corner: speaker }
  const person = speaker ?? people.find((p) => p.id === me)
  return { main: person ? { person, screen: false } : null, corner: null }
}
