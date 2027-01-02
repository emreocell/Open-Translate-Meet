import { untrack } from 'svelte'
import type { Call } from './call.svelte'
import { follow, NOBODY } from './mini'

/** Who has the floor, for the time a component is there. */
export function watchFloor(call: () => Call) {
  let floor = $state.raw(NOBODY)
  $effect(() => {
    const now = call()
    const look = () => {
      const others = now.speaking.filter((id) => id !== now.me)
      floor = follow(floor, others, Date.now())
    }
    untrack(look)
    const timer = setInterval(look, 200)
    return () => clearInterval(timer)
  })
  return {
    get id() {
      return floor.id
    },
  }
}
