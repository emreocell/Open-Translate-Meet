export interface Choice {
  value: string
  label: string
  /** Shown softer next to the label, and found by the search too */
  detail?: string
  group?: string
  /** Address of a small round picture in front of the label */
  flag?: string
}

/** Lets "turkce" find "Türkçe" and "espanol" find "Español". */
const plain = (text: string) =>
  text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replaceAll('ı', 'i')

/** Choices with the text somewhere in them. Those that start with it come first. */
export function search(choices: Choice[], text: string): Choice[] {
  const wanted = plain(text.trim())
  if (!wanted) return choices
  const rank = (choice: Choice) => {
    const names = [choice.label, choice.detail ?? '', choice.value].map(plain)
    if (names.some((n) => n.startsWith(wanted))) return 0
    return names.slice(0, 2).some((n) => n.includes(wanted)) ? 1 : 2
  }
  return choices
    .map((choice) => ({ choice, rank: rank(choice) }))
    .filter((c) => c.rank < 2)
    .toSorted((a, b) => a.rank - b.rank)
    .map((c) => ({ ...c.choice, group: undefined }))
}
