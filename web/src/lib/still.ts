/** The largest picture in bytes. The server takes a little more */
export const LARGEST = 600_000
const EDGE = { camera: 1280, screen: 1568 }
/** Some cameras and all browsers need a moment for the first frame */
const PATIENCE = 4000

/** The size of a picture whose longer side is at most `edge`. */
export function fit(width: number, height: number, edge: number) {
  const scale = Math.min(1, edge / Math.max(width, height))
  const side = (length: number) => Math.max(1, Math.round(length * scale))
  return { width: side(width), height: side(height) }
}

/** Encodes until it is small enough: first with less quality, then with fewer pixels. */
export function shrink(
  width: number,
  height: number,
  encode: (width: number, height: number, quality: number) => string,
): string | null {
  for (const scale of [1, 0.75, 0.5]) {
    const size = fit(width * scale, height * scale, Infinity)
    for (const quality of [0.8, 0.65, 0.5]) {
      const base64 = encode(size.width, size.height, quality)
      if ((base64.length * 3) / 4 <= LARGEST) return base64
    }
  }
  return null
}

/**
 * One picture from a camera or a screen, as a JPEG in base64. It goes through a video element,
 * because that is what every browser turns upright. `ImageCapture` is missing in Safari.
 */
export async function still(
  track: MediaStreamTrack,
  kind: keyof typeof EDGE,
): Promise<string | null> {
  if (track.readyState !== 'live') return null
  const video = document.createElement('video')
  Object.assign(video, { muted: true, playsInline: true, srcObject: new MediaStream([track]) })
  // Safari draws nothing from a video that is not on the page.
  video.style.cssText =
    'position:fixed;inline-size:1px;block-size:1px;opacity:0;pointer-events:none'
  video.ariaHidden = 'true'
  document.body.append(video)
  try {
    if (!(await ready(video))) return null
    const { width, height } = fit(video.videoWidth, video.videoHeight, EDGE[kind])
    const canvas = document.createElement('canvas')
    return shrink(width, height, (w, h, quality) => {
      Object.assign(canvas, { width: w, height: h })
      const paint = canvas.getContext('2d', { alpha: false })!
      paint.imageSmoothingQuality = 'high'
      paint.drawImage(video, 0, 0, w, h)
      return canvas.toDataURL('image/jpeg', quality).split(',')[1] ?? ''
    })
  } finally {
    video.srcObject = null
    video.remove()
  }
}

/** Resolves when there is a frame to draw. */
function ready(video: HTMLVideoElement): Promise<boolean> {
  return new Promise((resolve) => {
    const look = () => {
      if (video.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA && video.videoWidth) resolve(true)
    }
    for (const event of ['loadeddata', 'playing', 'resize']) video.addEventListener(event, look)
    setTimeout(resolve, PATIENCE, false)
    video.play().then(look, () => {})
  })
}
