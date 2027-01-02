<script lang="ts">
  import { untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { paintFace } from '../lib/faces'
  import { watchFloor } from '../lib/floor.svelte'
  import type { Media } from '../lib/media.svelte'
  import { frame } from '../lib/mini'

  /**
   * The mini window of browsers that float only a video, like those of phones and Safari. It shows
   * the speaker or the shared screen, without buttons.
   */
  let {
    call,
    media,
    open = $bindable(false),
  }: { call: Call; media: Media; open?: boolean } = $props()

  const floor = watchFloor(() => call)
  const shot = $derived(frame(call.people, call.me, floor.id).main)
  const track = $derived.by(() => {
    if (!shot) return undefined
    const { person, screen } = shot
    if (person.id === call.me) return (media.cameraOn && media.camera) || undefined
    if (!(screen ? person.screen : person.camera)) return undefined
    return call.stream(person.id, screen ? 'screen' : 'camera')?.getVideoTracks()[0]
  })

  // Browsers take the window away when its video gets another source, but not for another track.
  const source = new MediaStream()
  let video: HTMLVideoElement

  const swap = (next: MediaStreamTrack) => {
    for (const old of source.getTracks()) if (old !== next) source.removeTrack(old)
    source.addTrack(next)
    void video.play().catch(() => {})
  }

  const faceId = $derived(shot?.person.id)
  const faceName = $derived(shot?.person.name ?? '')
  $effect(() => {
    if (track) return swap(track)
    if (faceId === undefined) return
    const canvas = Object.assign(document.createElement('canvas'), { width: 640, height: 360 })
    const paint = canvas.getContext('2d')!
    const draw = () => {
      paint.fillStyle = '#1c212d'
      paint.fillRect(0, 0, 640, 360)
      paintFace(paint, { id: faceId, name: faceName }, 320, 180, 80)
    }
    const still = canvas.captureStream().getVideoTracks()[0]!
    swap(still)
    draw()
    // Only a new drawing sends a picture, and whoever looks later needs one too.
    const timer = setInterval(draw, 1000)
    return () => {
      clearInterval(timer)
      still.stop()
    }
  })

  // The tab is in the background, so its tiles ask for no pictures.
  const place = {}
  $effect(() => {
    if (!open || !shot || shot.screen || shot.person.id === call.me) return
    const { id } = shot.person
    call.want(place, id, 'medium')
    return () => call.want(place, id, 'off')
  })

  export async function float() {
    await video.requestPictureInPicture()
  }
  export async function close() {
    if (document.pictureInPictureElement === video) await document.exitPictureInPicture()
  }
  $effect(() => () => untrack(() => void close().catch(() => {})))
</script>

<video
  {@attach (element: HTMLVideoElement) => {
    video = element
    element.srcObject = source
    element.addEventListener('enterpictureinpicture', () => (open = true))
    element.addEventListener('leavepictureinpicture', () => (open = false))
  }}
  muted
  playsinline
  aria-hidden="true"
  tabindex="-1"
></video>

<style>
  video {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    opacity: 0;
    pointer-events: none;
  }
</style>
