import { guestOrigin, roomIdFrom } from './api'
import { rememberRoom } from './settings.svelte'

export interface Route {
  room: string | null
  /** Anything in the address that is neither home nor a room */
  unknown: boolean
  /** Running inside another site */
  embedded: boolean
  name: string | null
  lang: string | null
  theme: string | null
}

function read(): Route {
  const { pathname, search, hash } = location
  const query = new URLSearchParams(search)
  const room = pathname.startsWith('/r/') ? roomIdFrom(pathname) : null
  const hostKey = new URLSearchParams(hash.slice(1)).get('host')
  if (room && hostKey) {
    rememberRoom({ id: room, name: '', hostKey, at: Date.now() })
    // Whoever copies the address now must not hand out host rights with it.
    history.replaceState(null, '', pathname + search)
  }
  return {
    room,
    unknown: !room && pathname !== '/',
    embedded: query.has('embed'),
    name: query.get('name'),
    lang: query.get('lang'),
    theme: query.get('theme'),
  }
}

let current = $state(read())
addEventListener('popstate', () => (current = read()))

export const route = {
  get now() {
    return current
  },
  go(path: string) {
    history.pushState(null, '', path)
    current = read()
    scrollTo(0, 0)
  },
}

let shared: string | null = null
export const shareAt = (address: string | null) => void (shared = address)
export const roomLink = (id: string) => `${guestOrigin(location.origin, shared)}/r/${id}`

/** Opens the meeting with the host's rights. What follows the # never reaches the server. */
export const hostLink = (id: string, key: string) =>
  `${roomLink(id)}#host=${encodeURIComponent(key)}`

/** Tells the page around an embedded meeting what is going on. */
export function tellHost(event: string, detail: Record<string, unknown> = {}) {
  if (window.parent !== window) {
    window.parent.postMessage({ source: 'open-translate-meet', event, ...detail }, '*')
  }
}
