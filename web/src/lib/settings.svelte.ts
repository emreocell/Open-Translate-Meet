// What this browser remembers. Nothing here is sent anywhere except the name and languages.
import { backgroundFrom, type Background } from './background/choices'
import type { Corner } from './layout'
import type { View } from './stage'

interface Saved {
  name: string
  /** Language of the app itself. Follows `lang` when it can, until someone picks one */
  ui: string | null
  lang: string | null
  spoken: string | null
  interpret: boolean
  captions: boolean
  captionSize: number
  /** How loud the original voice stays under the interpreter */
  original: number
  micId: string | null
  cameraId: string | null
  speakerId: string | null
  micOn: boolean
  cameraOn: boolean
  /** What others see behind this person. The names are in background/choices.ts */
  background: Background
  /** Filters noise out of the own voice. It would also filter music */
  noise: boolean
  sounds: boolean
  /** Opens the mini window when the meeting's tab goes to the background */
  mini: boolean
  /** Null leaves the choice to the server */
  theme: string | null
  /** Null follows the system */
  scheme: 'light' | 'dark' | null
  /** How the pictures of a meeting are laid out */
  view: View
  /** Where the small picture sits when two people talk */
  corner: Corner
}

export interface OwnRoom {
  id: string
  name: string
  hostKey: string
  at: number
}

const DEFAULTS: Saved = {
  name: '',
  ui: null,
  lang: null,
  spoken: null,
  interpret: true,
  captions: true,
  captionSize: 1,
  original: 0.15,
  micId: null,
  cameraId: null,
  speakerId: null,
  micOn: true,
  cameraOn: true,
  background: 'none',
  noise: true,
  sounds: true,
  mini: true,
  theme: null,
  scheme: null,
  view: 'auto',
  corner: 'topEnd',
}

// Storage throws when cookies are blocked, which is common inside embeds.
function read<T>(key: string, fallback: T): T {
  try {
    const text = localStorage.getItem(key)
    return text ? JSON.parse(text) : fallback
  } catch {
    return fallback
  }
}

function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // The settings then last until the tab closes.
  }
}

export const settings = $state<Saved>({ ...DEFAULTS, ...read<Partial<Saved>>('otm:settings', {}) })
settings.background = backgroundFrom(settings.background)

$effect.root(() => {
  $effect(() => write('otm:settings', settings))
})

/** A random name for this browser, so that a host can block it. It says nothing about the person. */
export const device = read<string | null>('otm:device', null) ?? newDevice()

function newDevice() {
  const bytes = crypto.getRandomValues(new Uint8Array(18))
  const name = btoa(String.fromCharCode(...bytes))
  write('otm:device', name)
  return name
}

/** Rooms made in this browser, so their host can come back as host. */
export const ownRooms = $state<OwnRoom[]>(read<OwnRoom[]>('otm:rooms', []))

export function rememberRoom(room: OwnRoom) {
  forgetRoom(room.id)
  ownRooms.unshift(room)
  ownRooms.splice(8)
  write('otm:rooms', ownRooms)
}

export function forgetRoom(id: string) {
  const index = ownRooms.findIndex((r) => r.id === id)
  if (index >= 0) ownRooms.splice(index, 1)
  write('otm:rooms', ownRooms)
}

export const hostKeyFor = (id: string) => ownRooms.find((r) => r.id === id)?.hostKey
