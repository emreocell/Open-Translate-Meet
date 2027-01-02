export interface ServerConfig {
  brand: string
  theme: string
  version: string
  needsCreateKey: boolean
  speech: boolean
  text: boolean
  languages: string[]
  /** Set when the server sits behind a home router */
  stun: string | null
  /** Where guests reach the server while it is shared through a tunnel or Tailscale */
  address: string | null
  /** Page where people book a meeting with whoever runs this server */
  booking: string | null
}

export interface Preview {
  id: string
  name: string
  locked: boolean
  lobby: boolean
  needsPassword: boolean
  running: boolean
}

export interface NewRoom {
  name?: string
  password?: string
  lobby?: boolean
  /** Names and terms, one per line */
  glossary?: string
  createKey?: string
}

export type ApiError = 'createKey' | 'tooManyTries' | 'full' | 'notFound' | 'offline'

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response
  try {
    response = await fetch(path, init)
  } catch {
    throw new Error('offline')
  }
  if (!response.ok) {
    const body = await response.json().catch(() => ({}))
    throw new Error(body.error ?? 'offline')
  }
  return response.json()
}

export const getConfig = () => call<ServerConfig>('/api/config')

export const getRoom = (id: string) => call<Preview>(`/api/rooms/${encodeURIComponent(id)}`)

export const createRoom = (room: NewRoom) =>
  call<{ id: string; hostKey: string }>('/api/rooms', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(room),
  })

/** Accepts a full link or just the code. */
export function roomIdFrom(text: string): string | null {
  const match = text.trim().match(/(?:^|\/r\/)([a-z]{3}-[a-z]{4}-[a-z]{3})(?:$|[/?#])/i)
  return match?.[1]?.toLowerCase() ?? null
}

/** The address for guests. `localhost` means something else on every computer, so when the server is
    shared, its shared address is used instead. */
export function guestOrigin(origin: string, shared: string | null | undefined): string {
  const local = /^(localhost|127\.0\.0\.1|\[::1\])$/.test(new URL(origin).hostname)
  return (local && shared) || origin
}

/** Whether a link leads nowhere on any other device. */
export const onlyHere = (link: string) =>
  /^(localhost|.*\.localhost|127\..*|\[::1\])$/.test(new URL(link).hostname)
