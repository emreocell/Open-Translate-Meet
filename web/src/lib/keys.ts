export type Action = 'mic' | 'camera' | 'talk' | 'hand' | 'chat' | 'people' | 'view' | 'help'
/**
 * What has the focus: nothing that needs keys, a field for text, a button someone reached with the
 * keyboard, or something in a menu or dialog
 */
export type Focus = 'free' | 'typing' | 'control' | 'layer'

export type Press = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'isComposing' | 'keyCode'
> & { getModifierState(key: string): boolean }

export const isMac = typeof navigator !== 'undefined' && /Mac|iP(hone|ad)/.test(navigator.platform)

const WITH_CTRL: Record<string, Action> = { d: 'mic', e: 'camera' }
const WITH_ALT: Record<string, Action> = { h: 'hand', c: 'chat', p: 'people' }

/** The letter on the key. Cyrillic or Greek keyboards have none, so there its place counts. */
function letter({ key, code }: Press, place: boolean) {
  if (!place && /\p{Script=Latin}/u.test(key)) return key.toLowerCase()
  return /^Key[A-Z]$/.test(code) ? code.slice(3).toLowerCase() : ''
}

/**
 * Whether the key only confirms a word in Japanese or Chinese input. Safari says that the writing is
 * over before it reports that key, and then only the old code 229 tells.
 */
export const composing = (event: Pick<KeyboardEvent, 'isComposing' | 'keyCode'>) =>
  event.isComposing || event.keyCode === 229

/** What a key press means in a meeting. */
export function actionFor(press: Press, focus: Focus, mac = isMac): Action | null {
  if (composing(press)) return null
  const { ctrlKey, metaKey, altKey, shiftKey, key, code } = press
  // On Turkish and many other keyboards AltGr writes signs like @ and €, and Windows reports it as
  // Ctrl and Alt together.
  if (press.getModifierState('AltGraph') || (ctrlKey && altKey)) return null
  if (ctrlKey || metaKey) {
    return shiftKey || altKey ? null : (WITH_CTRL[letter(press, false)] ?? null)
  }
  if (altKey) {
    if (shiftKey || focus === 'typing' || focus === 'layer') return null
    // On a Mac this key writes other letters: Option and C is a ç.
    return WITH_ALT[letter(press, mac)] ?? null
  }
  if (code === 'Space' && !shiftKey) return focus === 'free' ? 'talk' : null
  if (focus !== 'free' && focus !== 'control') return null
  // By its sign, since every keyboard has it elsewhere.
  if (key === '?') return 'help'
  return !shiftKey && letter(press, false) === 'v' ? 'view' : null
}

/** `pointed` says that a mouse or finger put the focus there, not the keyboard. */
export function focusOf(target: EventTarget | null, pointed: boolean): Focus {
  if (!(target instanceof HTMLElement)) return 'free'
  if (
    target.isContentEditable ||
    target.matches('textarea, select, [role="combobox"], input:not([type="checkbox"])')
  ) {
    return 'typing'
  }
  if (target.closest('dialog, [popover]')) return 'layer'
  // A button clicked with the mouse keeps the focus, but nobody expects the space bar to press it.
  // The browser's own :focus-visible is no help here: it changes with the first key.
  return !pointed && target.matches('button, a, summary, input, [tabindex]') ? 'control' : 'free'
}

/** How a key is called on this computer. */
export const cap = (key: 'Ctrl' | 'Alt', mac = isMac) => (mac ? { Ctrl: '⌘', Alt: '⌥' }[key] : key)
