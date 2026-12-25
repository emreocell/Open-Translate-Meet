<script lang="ts">
  import type { Call } from '../lib/call.svelte'
  import type { PeerId, Track } from '../lib/protocol'
  import { settings } from '../lib/settings.svelte'
  import { volumeOf } from '../lib/volume'

  let {
    call,
    id,
    track,
    onblocked,
  }: {
    call: Call
    id: PeerId
    track: Extract<Track, 'mic' | 'screenAudio' | 'interpreter'>
    onblocked: (retry: () => void) => void
  } = $props()

  let audio: HTMLAudioElement
  const stream = $derived(call.stream(id, track))
  const volume = $derived(volumeOf(call, id, track) * call.loudness(id))

  $effect(() => {
    audio.srcObject = stream ?? null
    if (stream) audio.play().catch(() => onblocked(() => void audio.play().catch(() => {})))
  })

  $effect(() => {
    audio.volume = volume
    // iPhones ignore the volume, so there the original is either on or off.
    audio.muted = audio.volume !== volume && volume < 0.5
  })

  $effect(() => {
    if (settings.speakerId && 'setSinkId' in audio) {
      audio.setSinkId(settings.speakerId).catch(() => {})
    }
  })
</script>

<!-- Hearing people is the point of joining, and joining takes a click. -->
<!-- svelte-ignore a11y_autoplay -->
<audio bind:this={audio} autoplay data-person={id} data-track={track}></audio>
