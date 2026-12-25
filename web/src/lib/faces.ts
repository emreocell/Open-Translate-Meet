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
