/** The text and place of the hint for whatever the pointer or the keyboard is on. */
export interface Tip {
  text: string
  keys: string | undefined
  x: number
  y: number
  below: boolean
}

/** Centers the hint over its element, and keeps it inside the window. */
export function place(
  target: Pick<DOMRect, 'left' | 'top' | 'bottom' | 'width'>,
  size: { width: number; height: number },
  viewWidth: number,
): Pick<Tip, 'x' | 'y' | 'below'> {
  const GAP = 8
  const middle = target.left + target.width / 2 - size.width / 2
  const x = Math.max(GAP, Math.min(middle, viewWidth - size.width - GAP))
  const below = target.top - size.height - GAP < GAP
  return { x, y: below ? target.bottom + GAP : target.top - size.height - GAP, below }
}
