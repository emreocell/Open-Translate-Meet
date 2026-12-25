import type { AnimationItem } from 'lottie-web'

/** The ones people send most in meetings: praise, feelings, and signs that save an interruption. */
export const EMOJI = [
  ...['👍', '❤️', '👏', '😂', '🎉', '🫡'],
  ...['🙏', '🔥', '💯', '😍', '🥳', '😮'],
  ...['👋', '🤝', '🙌', '💪', '🚀', '✅'],
  ...['🤔', '👀', '🤯', '😎', '😢', '👎'],
]

const files = import.meta.glob<string>('../assets/emoji/*.{webp,json}', {
  eager: true,
  query: '?url',
  import: 'default',
})
const file = (emoji: string, type: 'webp' | 'json') => {
  const code = [...emoji].map((c) => c.codePointAt(0)!.toString(16)).join('_')
  return files[`../assets/emoji/${code}.${type}`]
}

/** A picture of the emoji. Bots may send others, which have none and show as text. */
export const still = (emoji: string) => file(emoji, 'webp')

const loaded = new Map<string, Promise<unknown>>()

/** Plays the emoji inside an element until the returned function is called. */
export function play(emoji: string, container: HTMLElement, onready: () => void): () => void {
  const url = file(emoji, 'json')
  if (!url || matchMedia('(prefers-reduced-motion: reduce)').matches) return () => {}
  let animation: AnimationItem | undefined
  let over = false
  const data = loaded.get(url) ?? fetch(url).then((r) => r.json())
  loaded.set(url, data)
  // The player only loads once someone reacts.
  Promise.all([import('lottie-web/build/player/lottie_light'), data])
    .then(([{ default: lottie }, data]) => {
      if (over) return
      // The player changes the data while it plays.
      const animationData = structuredClone(data)
      animation = lottie.loadAnimation({ container, renderer: 'svg', animationData })
      animation.addEventListener('DOMLoaded', onready)
    })
    .catch(() => loaded.delete(url))
  return () => {
    over = true
    animation?.destroy()
  }
}
