/** Phones and tablets, where a finger is the main way to point. */
export const touch = typeof matchMedia !== 'undefined' && matchMedia('(pointer: coarse)').matches
