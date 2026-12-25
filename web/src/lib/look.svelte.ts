import { route } from './route.svelte'
import { settings } from './settings.svelte'
import { themeFrom, type Theme } from './themes'

// A page that embeds a meeting may ask for a theme. That holds until the visitor picks one.
let asked = $state(themeFrom(route.now.theme))
let server = $state<Theme>('sky')

export const look = {
  get theme(): Theme {
    return asked ?? themeFrom(settings.theme) ?? server
  },
  set theme(theme) {
    asked = null
    settings.theme = theme
  },
  /** What the server shows to people who never picked a theme */
  suggest(theme: string) {
    server = themeFrom(theme) ?? 'sky'
  },
}

$effect.root(() => {
  $effect(() => {
    document.documentElement.dataset.theme = look.theme
  })
  // public/scheme.js does the same before the first paint.
  $effect(() => {
    document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]')!.content =
      settings.scheme ?? 'light dark'
  })
})
