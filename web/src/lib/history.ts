// What was said and written, across lost connections and restarts of the server.

interface Item {
  id: number
  at: number
}

/**
 * Adds what the server sends to what is already here. It sends only the last ones, so older ones
 * stay. From its first one on its word counts: what is missing there was deleted.
 */
export function merge<T extends Item>(old: T[], fresh: T[], max: number): T[] {
  const first = fresh[0]?.id ?? 0
  return [...old.filter((item) => item.id < first), ...fresh].slice(-max)
}

/** Whether both come from the same meeting. Every server counts from one, but never at the same time. */
export function overlaps(old: Item[], fresh: Item[]): boolean {
  const times = new Map(old.map((item) => [item.id, item.at]))
  return fresh.some((item) => times.get(item.id) === item.at)
}

/** Keeps items to read and save when the server starts counting again. Their ids go below zero. */
export function archive<T extends Item>(items: T[]): T[] {
  return items.map((item, i) => ({ ...item, id: i - items.length }))
}
