/** What can be behind a person. `picture` is their own one. */
export const BACKGROUNDS = [
  'none',
  'soft',
  'strong',
  'picture',
  'studio',
  'daylight',
  'evening',
  'arch',
  'flow',
  'lights',
  'aurora',
  'night',
] as const
export type Background = (typeof BACKGROUNDS)[number]

const MOVING = ['flow', 'lights', 'aurora', 'night'] as const
/** Drawn by the graphics card, see scenes.ts */
export type Scene = 'studio' | 'daylight' | 'evening' | 'arch' | (typeof MOVING)[number]

export const isMoving = (name: Background) => (MOVING as readonly string[]).includes(name)
export const isScene = (name: Background): name is Scene =>
  !['none', 'soft', 'strong', 'picture'].includes(name)

/**
 * Reads a saved choice. One that is not known here any more still means that somebody did not want
 * to show their room.
 */
export function backgroundFrom(name: unknown): Background {
  if (typeof name !== 'string' || name in {}) return 'none'
  return BACKGROUNDS.find((b) => b === name) ?? 'strong'
}
