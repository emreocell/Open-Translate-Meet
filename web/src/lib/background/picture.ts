// The own picture for the background. It stays in this browser.
import { fit } from '../still'

const EDGE = 1920
const KEY = 'own'
/** Where nothing can be stored, as in some private windows, it lasts until the page closes */
let kept: Blob | null = null

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('otm-background', 1)
    request.onupgradeneeded = () => request.result.createObjectStore('pictures')
    request.onsuccess = () => resolve(request.result)
    request.onerror = request.onblocked = () => reject(request.error)
  })
}

async function pictures<T>(
  mode: IDBTransactionMode,
  run: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  const database = await open()
  try {
    return await new Promise((resolve, reject) => {
      const work = database.transaction('pictures', mode)
      const request = run(work.objectStore('pictures'))
      work.oncomplete = () => resolve(request.result)
      work.onerror = work.onabort = () => reject(work.error)
    })
  } finally {
    database.close()
  }
}

export async function loadPicture(): Promise<Blob | null> {
  if (kept) return kept
  kept = (await pictures('readonly', (s) => s.get(KEY)).catch(() => null)) ?? null
  return kept
}

/** Makes it smaller and keeps it. Throws when the file is no picture that this browser knows. */
export async function savePicture(file: Blob): Promise<Blob> {
  const image = await createImageBitmap(file)
  const { width, height } = fit(image.width, image.height, EDGE)
  const canvas = Object.assign(document.createElement('canvas'), { width, height })
  const paint = canvas.getContext('2d', { alpha: false })!
  paint.imageSmoothingQuality = 'high'
  paint.drawImage(image, 0, 0, width, height)
  image.close()
  // Painting it anew also drops what a photo says about its place and time.
  const small = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.9))
  if (!small) throw new Error('This picture is too large')
  kept = small
  await pictures('readwrite', (s) => s.put(small, KEY)).catch((error) => console.warn(error))
  return small
}

export async function removePicture() {
  kept = null
  await pictures('readwrite', (s) => s.delete(KEY)).catch((error) => console.warn(error))
}
