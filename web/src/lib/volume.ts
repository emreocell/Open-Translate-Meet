import type { Call } from './call.svelte'
import type { PeerId, Track } from './protocol'
import { settings } from './settings.svelte'

/** iPhones leave the volume to their buttons. There a voice can only be on or off. */
export const canSetVolume = (() => {
  if (typeof document === 'undefined') return true
  const audio = document.createElement('audio')
  audio.volume = 0.5
  return audio.volume === 0.5
})()

/**
 * How loud this person hears somebody: what they chose for them, and under the interpreter less of
 * the original voice. It only steps back while there really is an interpreter to hear.
 */
export function volumeOf(call: Call, id: PeerId, track: Track): number {
  const interpreter = call.interpreters.get(id)
  const translated =
    track === 'mic' &&
    call.features.speech &&
    settings.interpret &&
    interpreter?.state === 'live' &&
    !interpreter.same
  return (translated ? settings.original : 1) * call.loudness(id)
}
