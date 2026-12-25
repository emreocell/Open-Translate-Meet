import en from '../locales/en'
import { direction, sameLanguage } from './languages'
import { settings } from './settings.svelte'

/** Every other language has to provide exactly these messages. */
export type Messages = typeof en

const loaders: Record<string, () => Promise<{ default: Messages }>> = {
  tr: () => import('../locales/tr'),
}

export const UI_LANGUAGES = ['en', ...Object.keys(loaders)].sort()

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

export const clock = (at: number) =>
  new Intl.DateTimeFormat(i18n.lang, { hour: '2-digit', minute: '2-digit' }).format(at)
