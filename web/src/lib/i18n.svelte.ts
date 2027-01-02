import en from '../locales/en'
import { direction, nativeName, sameLanguage } from './languages'
import { settings } from './settings.svelte'

/** Every other language has to provide exactly these messages. */
export type Messages = typeof en

/** A file in locales/ is all a new language needs. */
const files = import.meta.glob<{ default: Messages }>(['../locales/*.ts', '!../locales/en.ts'])
const loaders = Object.fromEntries(
  Object.entries(files).map(([path, load]) => [path.split('/').pop()!.slice(0, -3), load]),
)

/** Latin letters first, then the others, each in the order of their own names */
export const UI_LANGUAGES = ['en', ...Object.keys(loaders)].sort((a, b) =>
  nativeName(a).localeCompare(nativeName(b), 'en'),
)

export const i18n = $state<{ lang: string; m: Messages }>({ lang: 'en', m: en })

export async function setUiLanguage(lang: string, remember = true) {
  if (remember) settings.ui = lang
  const load = loaders[lang]
  const m = load ? (await load()).default : en
  i18n.m = m
  i18n.lang = lang
  document.documentElement.lang = lang
  document.documentElement.dir = direction(lang)
}

export function startUiLanguage() {
  const wanted = settings.ui ? [settings.ui] : navigator.languages
  const found = wanted
    .map((w) => UI_LANGUAGES.find((l) => sameLanguage(l, w)))
    .find((l) => l !== undefined)
  return setUiLanguage(found ?? 'en', false).catch(() => {})
}

/** Like "2 January, 14:05" */
export const day = (at: number) =>
  new Intl.DateTimeFormat(i18n.lang, {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit',
  }).format(at)

export const clock = (at: number) =>
  new Intl.DateTimeFormat(i18n.lang, { hour: '2-digit', minute: '2-digit' }).format(at)
