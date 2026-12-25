/** Photos make PNG files of several megabytes. Chrome itself can write something smaller. */
export async function toWebp(page, png, quality = 0.9) {
  const url = await page.evaluate(
    async ([data, quality]) => {
      const image = new Image()
      image.src = data
      await image.decode()
      const canvas = new OffscreenCanvas(image.width, image.height)
      canvas.getContext('2d').drawImage(image, 0, 0)
      const blob = await canvas.convertToBlob({ type: 'image/webp', quality })
      return new Promise((done) => {
        const reader = new FileReader()
        reader.onload = () => done(reader.result)
        reader.readAsDataURL(blob)
      })
    },
    [`data:image/png;base64,${png.toString('base64')}`, quality],
  )
  return Buffer.from(url.split(',')[1], 'base64')
}
