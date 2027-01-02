import tall from '@mediapipe/selfie_segmentation/selfie_segmentation.tflite?url'
import wide from '@mediapipe/selfie_segmentation/selfie_segmentation_landscape.tflite?url'
import { readModel, type Model } from './model'
import type { Format } from './painter'

/** Fetches the network from our own server. Pictures never go there. */
export async function loadModel(format: Format): Promise<Model> {
  const answer = await fetch({ wide, tall }[format])
  if (!answer.ok) throw new Error(`The model did not load: ${answer.status}`)
  return readModel(await answer.arrayBuffer())
}
