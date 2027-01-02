import { describe, expect, it } from 'vitest'
import { entries, tooMuch } from './glossary'

const lines = (count: number, length: number) =>
  Array.from({ length: count }, (_, i) => String(i).padStart(length, '0')).join('\n')

describe('a list of names and terms', () => {
  it('counts lines that say something', () => {
    expect(entries('')).toBe(0)
    expect(entries(' \r\nCloud Run\r\n\r\nsprint = tr: koşu\n')).toBe(2)
  })

  it('has the limits of the server', () => {
    expect(tooMuch(lines(100, 40))).toBe(false)
    expect(tooMuch(lines(101, 4))).toBe(true)
    expect(tooMuch(lines(1, 200))).toBe(false)
    expect(tooMuch(lines(1, 201))).toBe(true)
    expect(tooMuch(lines(21, 200))).toBe(true)
    expect(tooMuch('🙂'.repeat(200))).toBe(false)
  })

  it('does not count the signs between a term and its translation', () => {
    expect(tooMuch(`${'x'.repeat(190)} = pt-BR: ${'y'.repeat(5)}`)).toBe(false)
    expect(tooMuch(`${'x'.repeat(190)}\t${'y'.repeat(11)}`)).toBe(true)
  })
})
