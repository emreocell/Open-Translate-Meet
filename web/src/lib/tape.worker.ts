// Writes a recording to the disk while it runs. Only a worker can do that piece by piece, so that a
// browser that crashes leaves everything but the last moment behind.

/** Not in the types for pages */
interface Access {
  write(data: BufferSource, options: { at: number }): number
  flush(): void
  close(): void
}

let access: Access | undefined
let at = 0
/** Pieces wait for each other. */
let work = Promise.resolve()

async function open([folder, name]: string[]) {
  const root = await navigator.storage.getDirectory()
  const handle = await (
    await root.getDirectoryHandle(folder!, { create: true })
  ).getFileHandle(name!, { create: true })
  access = await (
    handle as unknown as { createSyncAccessHandle(): Promise<Access> }
  ).createSyncAccessHandle()
}

async function write(piece: Blob) {
  const bytes = new Uint8Array(await piece.arrayBuffer())
  for (let from = 0; from < bytes.length;) {
    const written = access!.write(bytes.subarray(from), { at })
    if (!written) throw new Error('no space')
    from += written
    at += written
  }
  access!.flush()
}

/** Takes where to write, then the pieces, then `null` for the end. */
onmessage = ({ data }: MessageEvent<string[] | Blob | null>) => {
  work = work.then(async () => {
    try {
      if (data instanceof Blob) await write(data)
      else if (data) {
        await open(data)
        postMessage('open')
      } else access?.close()
    } catch {
      postMessage('failed')
    }
    if (!data) postMessage('closed')
  })
}
