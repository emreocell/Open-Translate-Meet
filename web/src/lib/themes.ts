/** Colors of the grainy gradient: top, bottom, two that drift, and the bright spot. The other colors
    of a theme are in app.css. */
export const THEMES = {
  sky: ['#1b4aca', '#265cce', '#2b66e0', '#0d2689', '#9ccbff'],
  dusk: ['#3d2aa8', '#7a3591', '#5b3fd0', '#201a66', '#ffb09a'],
  forest: ['#0b5850', '#0f6152', '#0e6a78', '#063536', '#a4e6b4'],
  ember: ['#9c3518', '#87283f', '#b8481c', '#54161f', '#ffc06a'],
  rose: ['#9b2358', '#752a78', '#bb3468', '#4b1545', '#ffb3b0'],
  graphite: ['#363c47', '#434a57', '#4a5261', '#1b1f27', '#b9c3d1'],
} as const

export type Theme = keyof typeof THEMES

export const themeFrom = (name: string | null | undefined): Theme | null =>
  name && Object.hasOwn(THEMES, name) ? (name as Theme) : null
