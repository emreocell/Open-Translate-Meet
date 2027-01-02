/** Stands in for people without a picture. */
export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .map((word) => [...word][0]!)
    .filter((_, i, all) => i === 0 || i === all.length - 1)
    .join('')
    .toLocaleUpperCase()
}

/** Steps of the golden angle keep neighbours apart in color. */
export const hueOf = (seed: number) => (82 + seed * 137.5) % 360

/** The same stand-in on a canvas. */
export function paintFace(
  paint: CanvasRenderingContext2D,
  person: { id: number; name: string },
  x: number,
  y: number,
  radius: number,
) {
  const hue = hueOf(person.id)
  paint.fillStyle = `oklch(0.8 0.09 ${hue})`
  paint.beginPath()
  paint.arc(x, y, radius, 0, Math.PI * 2)
  paint.fill()
  paint.fillStyle = `oklch(0.27 0.06 ${hue})`
  paint.font = `640 ${radius * 0.8}px 'Manrope Variable', system-ui, sans-serif`
  paint.textAlign = 'center'
  paint.textBaseline = 'middle'
  paint.fillText(initials(person.name), x, y)
}
