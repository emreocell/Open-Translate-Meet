// Brings somebody back into their meeting after a reload. What that takes lies in sessionStorage only
// between two pages: a page writes it while it goes, and the next one takes it out at once. So there
// is nothing to find for a tab that was duplicated, which starts with a copy of that storage. Should
// one get hold of it anyway, a lock that lives as long as the first page keeps the seat safe.
import type { Seat } from './call.svelte'

export type Panel = 'people' | 'chat' | 'transcript'

export interface Kept {
  room: string
  at: number
  /** The tab it belongs to */
  tab: string
  seat: Seat
  mic: boolean
  camera: boolean
  panel: Panel | null
}

const KEY = 'otm:seat'
/** Nobody expects a camera to start because of a meeting from long ago. */
const TOO_OLD = 120_000
/** How long a page waits for the one before it to be gone */
const PATIENCE = { reload: 2000, other: 400 }

let tab = Math.random().toString(36).slice(2)
let held = false
export const tabName = () => tab

// Storage throws when cookies are blocked, which is common inside embeds.
export function keep(kept: Kept) {
  try {
    sessionStorage.setItem(KEY, JSON.stringify(kept))
  } catch {
    // Then a reload leads to the page before the meeting.
  }
}

/** Takes out what the last page left, if it is for this meeting. */
export function take(room: string | null, now = Date.now()): Kept | null {
  try {
    const text = sessionStorage.getItem(KEY)
    sessionStorage.removeItem(KEY)
    const kept: Kept | null = text && JSON.parse(text)
    return kept && kept.room === room && now - kept.at < TOO_OLD ? kept : null
  } catch {
    return null
  }
}

const forever = new Promise<never>(() => {})

/** Resolves once this page has the lock, which the browser only takes back when the page is gone. */
function lock(of: string, options: LockOptions = {}): Promise<boolean> {
  return new Promise((resolve) => {
    navigator.locks
      .request(`otm:tab:${of}`, options, () => {
        resolve(true)
        return forever
      })
      .catch(() => resolve(false))
  })
}

/** Shows copies of this tab that it lives. */
export function hold() {
  if (held || !navigator.locks) return
  held = true
  void lock(tab)
}

/** Whether the seat is really this tab's own, and not that of one it was copied from. */
export async function claim(kept: Kept): Promise<boolean> {
  const [page] = performance.getEntriesByType('navigation') as PerformanceNavigationTiming[]
  const reloaded = page?.type === 'reload'
  // Only secure pages have locks. Elsewhere a reload has to do as proof.
  if (!navigator.locks) return reloaded
  const signal = AbortSignal.timeout(reloaded ? PATIENCE.reload : PATIENCE.other)
  if (!(await lock(kept.tab, { signal }))) return false
  tab = kept.tab
  return (held = true)
}
