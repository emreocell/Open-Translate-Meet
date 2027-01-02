import { settings } from './settings.svelte'

let context: AudioContext | null = null

/** Notes in hertz. Quick ones answer a press, so they are shorter and softer. */
const TUNES = {
  enter: { notes: [523, 659, 784] },
  exit: { notes: [784, 659, 523] },
  join: { notes: [523, 784] },
  leave: { notes: [659, 440] },
  knock: { notes: [587, 587, 880] },
  chat: { notes: [880] },
  hand: { notes: [698, 932] },
  asked: { notes: [659, 880, 784] },
  record: { notes: [988, 988] },
  micOn: { notes: [587, 880], quick: true },
  micOff: { notes: [880, 587], quick: true },
  cameraOn: { notes: [659, 988], quick: true },
  cameraOff: { notes: [988, 659], quick: true },
} satisfies Record<string, { notes: number[]; quick?: boolean }>

/** Short synthesized chimes, so there are no sound files to load. */
export function chime(tune: keyof typeof TUNES) {
  if (!settings.sounds) return
  context ??= new AudioContext()
  if (context.state === 'suspended') {
    // Until the first click some browsers keep it asleep, and would play everything at once then.
    if (navigator.userActivation && !navigator.userActivation.hasBeenActive) return
    void context.resume()
  }
  const { currentTime, destination } = context
  const { notes, quick }: { notes: number[]; quick?: boolean } = TUNES[tune]
  const [step, length, loud] = quick ? [0.06, 0.12, 0.04] : [0.11, 0.24, 0.07]
  notes.forEach((frequency, i) => {
    const start = currentTime + 0.02 + i * step
    const tone = context!.createOscillator()
    const volume = context!.createGain()
    tone.type = 'sine'
    tone.frequency.value = frequency
    volume.gain.setValueAtTime(0, start)
    volume.gain.linearRampToValueAtTime(loud, start + 0.012)
    volume.gain.exponentialRampToValueAtTime(0.0001, start + length)
    tone.connect(volume).connect(destination)
    tone.start(start)
    tone.stop(start + length + 0.02)
  })
}
