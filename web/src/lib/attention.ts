/** "(2) Weekly" while two things wait for someone. */
export const titled = (title: string, waiting: number) =>
  waiting ? `(${waiting > 99 ? '99+' : waiting}) ${title}` : title

/** The number on the icon of the installed app, where the system can show one. */
export function badge(waiting: number) {
  if (!('setAppBadge' in navigator)) return
  // Browsers refuse it in embeds and private windows, which is fine.
  void (waiting ? navigator.setAppBadge(waiting) : navigator.clearAppBadge()).catch(() => {})
}

/**
 * How much of the window the keyboard of a phone covers. iPhones lay it over the page and push the
 * page up. Others make the window smaller by themselves.
 */
export function covered(
  windowHeight: number,
  view: { height: number; offsetTop: number; scale: number },
): { top: number; bottom: number } {
  const hidden = windowHeight - view.height
  // Zooming in with two fingers makes the view smaller too, and bars of the browser come and go.
  if (view.scale > 1.01 || hidden < 120) return { top: 0, bottom: 0 }
  const top = Math.max(0, Math.round(view.offsetTop))
  return { top, bottom: Math.max(0, Math.round(hidden) - top) }
}
