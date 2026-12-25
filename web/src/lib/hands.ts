/** What fingers and the mouse do to pictures on the stage. Buttons on them stay buttons. */
export interface Hands {
  /** What a picture does under a finger: move with it, get closer, or neither */
  grabs: (key: string) => 'move' | 'look' | null
  /** Twice means shortly after the tap before */
  tap: (key: string, twice: boolean) => void
  /** To the next page or the one before */
  swipe: (step: 1 | -1) => void
  move: (dx: number, dy: number) => void
  drop: () => void
  /** Zooms at a point of the picture, counted from its middle, and shifts it */
  look: (factor: number, x: number, y: number, dx: number, dy: number) => void
}

const SLOP = 6
const SWIPE = 48
const TWICE = 300

/** Watches one element for all pictures inside, which name themselves with `data-picture`. */
export const hands = (on: Hands) => (root: HTMLElement) => {
  const down = new Map<number, { x: number; y: number }>()
  let picture: HTMLElement | null = null
  let grab: ReturnType<Hands['grabs']> = null
  let from = { x: 0, y: 0 }
  let moved = false
  let pinched = false
  let last = { key: '', at: -Infinity }

  const pictureAt = (target: EventTarget | null) =>
    target instanceof Element && !target.closest('button, a, input, dialog, [popover]')
      ? target.closest<HTMLElement>('[data-picture]')
      : null
  /** Middle of all fingers, and how far apart they are */
  const grip = () => {
    const points = [...down.values()]
    const x = points.reduce((sum, p) => sum + p.x, 0) / points.length
    const y = points.reduce((sum, p) => sum + p.y, 0) / points.length
    return { x, y, spread: Math.hypot(points[0]!.x - x, points[0]!.y - y) }
  }

  function start(e: PointerEvent) {
    if (e.button !== 0) return
    const at = pictureAt(e.target)
    if (!at) return
    down.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (down.size > 1) {
      moved = pinched = true
      return
    }
    picture = at
    grab = on.grabs(at.dataset.picture!)
    from = { x: e.clientX, y: e.clientY }
    moved = pinched = false
  }

  function go(e: PointerEvent) {
    if (!down.has(e.pointerId)) return
    const [dx, dy] = [e.clientX - from.x, e.clientY - from.y]
    if (!moved && Math.hypot(dx, dy) < SLOP) return
    if (!moved) root.setPointerCapture(e.pointerId)
    moved = true
    const before = grip()
    down.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (grab === 'move') on.move(dx, dy)
    if (grab !== 'look' || !picture) return
    const now = grip()
    const box = picture.getBoundingClientRect()
    const factor = down.size > 1 && before.spread ? now.spread / before.spread : 1
    const [x, y] = [now.x - box.x - box.width / 2, now.y - box.y - box.height / 2]
    on.look(factor, x, y, now.x - before.x, now.y - before.y)
  }

  function end(e: PointerEvent) {
    if (!down.delete(e.pointerId) || down.size) return
    if (grab === 'move') {
      if (moved) on.drop()
    } else if (moved && !pinched && e.type === 'pointerup' && e.pointerType === 'touch') {
      const [dx, dy] = [e.clientX - from.x, e.clientY - from.y]
      const across = getComputedStyle(root).direction === 'rtl' ? -dx : dx
      const way = Math.abs(dx) > Math.abs(dy) ? across : dy
      if (Math.abs(way) > SWIPE) on.swipe(way < 0 ? 1 : -1)
    }
    grab = null
  }

  function click(e: MouseEvent) {
    const at = pictureAt(e.target)
    if (!at || moved) return
    const key = at.dataset.picture!
    // Two pictures one after the other are two taps, however fast.
    const twice = key === last.key && e.timeStamp - last.at < TWICE
    last = { key, at: twice ? -Infinity : e.timeStamp }
    on.tap(key, twice)
  }

  const stop = new AbortController()
  const { signal } = stop
  root.addEventListener('pointerdown', start, { signal })
  root.addEventListener('pointermove', go, { signal })
  root.addEventListener('pointerup', end, { signal })
  root.addEventListener('pointercancel', end, { signal })
  root.addEventListener('click', click, { signal })
  return () => stop.abort()
}
