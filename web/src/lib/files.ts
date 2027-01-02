// What can be sent in the chat. The server decides in the end, see src/files/check.rs. Checking here
// as well saves people from waiting for an upload that is refused.

import { fit } from './still'

/** Why a file does not go out. Each has its own words in the locales */
export type Problem =
  | 'tooLarge'
  | 'kind'
  | 'macros'
  | 'empty'
  | 'tooMany'
  | 'meetingFull'
  | 'serverFull'
  | 'notAllowed'
  | 'tooSlow'
  | 'offline'

export class Refused extends Error {
  constructor(readonly problem: Problem) {
    super(problem)
  }
}

const PROBLEMS: string[] = [
  'tooLarge',
  'kind',
  'macros',
  'empty',
  'tooMany',
  'meetingFull',
  'serverFull',
  'notAllowed',
  'tooSlow',
] satisfies Problem[]

/** What the server said. Everything else means that the line broke, or that we lost our seat. */
export const problemFrom = (error: unknown): Problem =>
  PROBLEMS.includes(error as string) ? (error as Problem) : 'offline'

const ENDINGS =
  'pdf txt csv md docx xlsx pptx odt ods odp mp3 m4a mp4 webm png jpg jpeg webp gif'.split(' ')
/** With `image/*`, phones offer the camera and the photos first. */
export const ACCEPT = ['image/*', ...ENDINGS.map((end) => `.${end}`)].join(',')
/** So many files can wait at a time. The server takes as many in a minute */
export const MOST = 10
/** Large enough to read a page in a photo. Most screens have less */
const EDGE = 2560
const SHOWN = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']

export const ending = (name: string) => /\.([^.]+)$/.exec(name)?.[1]?.toLowerCase() ?? ''
/** Whether the app shows it itself. Everything else is only for saving. */
export const isShown = (mime: string) => SHOWN.includes(mime)
/** A picture that gets drawn again before it goes out. A moving one would stop moving. */
export const isRedrawn = ({ type }: { type: string }) =>
  type.startsWith('image/') && type !== 'image/gif' && type !== 'image/svg+xml'

/** What is already clear before anything is sent */
export function problemOf(file: File, max: number): Problem | null {
  if (!file.size) return 'empty'
  if (isRedrawn(file)) return null
  if (!ENDINGS.includes(ending(file.name))) return 'kind'
  return file.size > max ? 'tooLarge' : null
}

/**
 * The name and the bytes that go out. Pictures are drawn again: that makes them smaller, and leaves
 * out where and with which device they were taken.
 */
export async function prepare(file: File, max: number): Promise<{ name: string; blob: Blob }> {
  if (!isRedrawn(file)) return { name: file.name, blob: file }
  const picture = await createImageBitmap(file, { imageOrientation: 'from-image' }).catch(() => {
    throw new Refused('kind')
  })
  const size = fit(picture.width, picture.height, EDGE)
  const canvas = Object.assign(document.createElement('canvas'), size)
  const paint = canvas.getContext('2d')!
  paint.imageSmoothingQuality = 'high'
  paint.drawImage(picture, 0, 0, size.width, size.height)
  picture.close()
  const encode = (type: string) =>
    new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, type, 0.88))
  let blob = await encode('image/webp')
  // Safari writes no WebP and returns a PNG. That is fine for a drawing, but huge for a photo.
  const drawing = file.type === 'image/png' && !!blob && blob.size <= max
  if (blob?.type !== 'image/webp' && !drawing) {
    // A JPEG has no transparent places, and they would turn black.
    paint.globalCompositeOperation = 'destination-over'
    paint.fillStyle = 'white'
    paint.fillRect(0, 0, size.width, size.height)
    blob = await encode('image/jpeg')
  }
  if (!blob) throw new Refused('kind')
  if (blob.size > max) throw new Refused('tooLarge')
  const end = blob.type.split('/')[1]!.replace('jpeg', 'jpg')
  return { name: `${file.name.replace(/\.[^.]*$/, '') || 'picture'}.${end}`, blob }
}

/** Like "1.2 MB", the way the language writes it. */
export function sizeText(bytes: number, lang: string): string {
  const [amount, unit] =
    bytes < 1 << 20
      ? [Math.max(1, bytes / 1024), 'kilobyte']
      : bytes < 1 << 30
        ? [bytes / (1 << 20), 'megabyte']
        : [bytes / (1 << 30), 'gigabyte']
  const maximumFractionDigits = amount < 10 ? 1 : 0
  return new Intl.NumberFormat(lang, { style: 'unit', unit, maximumFractionDigits }).format(amount)
}

/** Headers take only plain letters, so the name goes as it would in an address. */
export const headerName = (name: string) =>
  encodeURIComponent(name.slice(-200).replace(/\p{Surrogate}/gu, '_'))

/** Sends one file. `fetch` cannot tell how far it is. */
export function upload(
  url: string,
  pass: string,
  file: { name: string; blob: Blob },
  signal: AbortSignal,
  onprogress: (done: number) => void,
): Promise<{ id: string }> {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest()
    const fail = (error: unknown) => reject(new Refused(problemFrom(error)))
    request.open('POST', url)
    request.responseType = 'json'
    request.setRequestHeader('authorization', `Bearer ${pass}`)
    request.setRequestHeader('x-file-name', headerName(file.name))
    request.setRequestHeader('content-type', 'application/octet-stream')
    request.upload.onprogress = ({ loaded, total }) => onprogress(total ? loaded / total : 0)
    request.onload = () => {
      if (request.status === 201) return resolve(request.response)
      // A web server in front may have a limit of its own, and other words.
      fail(request.response?.error ?? (request.status === 413 ? 'tooLarge' : null))
    }
    request.onerror = request.onabort = fail
    signal.addEventListener('abort', () => request.abort())
    if (signal.aborted) fail(null)
    else request.send(file.blob)
  })
}
