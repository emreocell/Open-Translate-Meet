const names = new Map<string, Intl.DisplayNames>()

/** The name of a language, written in the language `inLang`. */
export function languageName(code: string, inLang: string): string {
  try {
    let display = names.get(inLang)
    if (!display) {
      display = new Intl.DisplayNames([inLang], { type: 'language', languageDisplay: 'standard' })
      names.set(inLang, display)
    }
    const name = display.of(code) ?? code
    return name.charAt(0).toLocaleUpperCase(inLang) + name.slice(1)
  } catch {
    return code
  }
}

/** A language in its own words, so people find theirs without knowing any other. */
export const nativeName = (code: string) => languageName(code, code)

const base = (code: string) => code.split('-')[0]!.toLowerCase()

export const sameLanguage = (a: string, b: string) => base(a) === base(b)

/** Short label for tight places: EN, TR, ZH. */
export const shortCode = (code: string) => base(code).toUpperCase()

/** The best supported match for the languages a browser asks for. */
export function pickLanguage(wanted: readonly string[], supported: readonly string[]): string {
  for (const tag of wanted) {
    const lower = tag.toLowerCase()
    const exact = supported.find((s) => s.toLowerCase() === lower)
    if (exact) return exact
    if (base(tag) === 'zh') {
      const traditional = /hant|tw|hk|mo/.test(lower)
      const chinese = traditional ? 'zh-Hant' : 'zh-Hans'
      if (supported.includes(chinese)) return chinese
    }
    const close = supported.find((s) => base(s) === base(tag))
    if (close) return close
  }
  return supported.includes('en') ? 'en' : (supported[0] ?? 'en')
}

const RTL = new Set(['ar', 'he', 'fa', 'ur', 'sd'])

export const direction = (code: string) => (RTL.has(base(code)) ? 'rtl' : 'ltr')
