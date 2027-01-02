/* The limits of src/glossary.rs. People hear of them before anything is sent, since the server leaves
   out what is too much. */
const LINES = 100
const LINE_CHARS = 200
const CHARS = 4000

const filled = (text: string) => text.split('\n').filter((line) => line.trim())

/** Characters without the signs between a term, its language and the translation, as the server counts */
function size(line: string) {
  const [term = '', ...rest] = line.split(/[=＝\t]/)
  const translation = rest.join('=').replace(/^(\s*[a-z]{2,3}([-_]\w{2,4})?)\s*[:：]\s*/i, '$1')
  return [...(term.trim() + translation.trim())].length
}

/** How many names and terms these lines hold. */
export const entries = (text: string) => filled(text).length

export function tooMuch(text: string): boolean {
  const sizes = filled(text).map(size)
  const all = sizes.reduce((sum, one) => sum + one, 0)
  return sizes.length > LINES || all > CHARS || sizes.some((one) => one > LINE_CHARS)
}
