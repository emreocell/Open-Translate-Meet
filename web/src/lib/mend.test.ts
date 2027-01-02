import { describe, expect, it, vi } from 'vitest'
import { mend } from './mend'

const bytes = (...parts: (string | number[])[]) =>
  new Blob(parts.map((p) => (typeof p === 'string' ? p : new Uint8Array(p))))

// Real recordings of both browsers, whole and cut off, are in tests/keep.spec.ts.
describe('a file that cannot be mended', () => {
  const files = {
    'an empty one': bytes(''),
    'some other kind': bytes('this is no video at all'),
    'an MP4 that ends after its beginning': bytes([0, 0, 0, 16], 'ftypisom', [0, 0, 0, 1]),
    'an MP4 with a broken box': bytes([0, 0, 0, 16], 'ftypisom', [0, 0, 0, 1, 0, 0, 0, 3], 'moov'),
    'a WebM that ends after its beginning': bytes([0x1a, 0x45, 0xdf, 0xa3, 0x84], 'abcdefgh'),
    'a WebM full of nonsense': bytes(
      [0x1a, 0x45, 0xdf, 0xa3, 0x80],
      [0x18, 0x53, 0x80, 0x67, 0x01, 255, 255, 255, 255, 255, 255, 255],
      'nonsense, nonsense',
    ),
  }
  it.each(Object.entries(files))('stays as it is: %s', async (_, file) => {
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(await mend(file)).toBe(file)
  })
})
