// Runs in the page before anything else. Replaces camera and microphone with a photo of somebody
// who does not exist (made with an image model, see scripts/people). The voice is switched on and
// off by the script.
;({ listening, speaking, seed }) => {
  let talking = false
  window.talk = (on) => (talking = on)

  const W = 1280
  const H = 720
  const canvas = Object.assign(document.createElement('canvas'), { width: W, height: H })
  const c = canvas.getContext('2d')
  const load = (src) => {
    const image = new Image()
    image.src = src
    return image
  }
  const faces = [load(listening), load(speaking)]
  let mouth = 0

  function draw(t) {
    // Nobody sits perfectly still, and a still picture would compress suspiciously well.
    const zoom = 1.03 + Math.sin(t / 2300 + seed) * 0.006
    const x = Math.sin(t / 1700 + seed) * 6
    const y = Math.sin(t / 1300 + seed) * 4
    c.setTransform(zoom, 0, 0, zoom, W / 2 + x, H / 2 + y)
    mouth += ((talking && Math.sin(t / 130) > -0.75 ? 1 : 0) - mouth) * 0.6
    faces.forEach((face, i) => {
      c.globalAlpha = i ? mouth : 1
      if (face.complete) c.drawImage(face, -W / 2, -H / 2, W, H)
    })
    c.globalAlpha = 1
  }
  setInterval(() => draw(performance.now()), 66)

  navigator.mediaDevices.getUserMedia = async (wanted) => {
    const tracks = []
    if (wanted.video) {
      await Promise.all(faces.map((face) => face.decode()))
      draw(0)
      tracks.push(canvas.captureStream(15).getVideoTracks()[0])
    }
    if (wanted.audio) {
      const audio = new AudioContext()
      await audio.resume()
      const out = audio.createMediaStreamDestination()
      const voice = audio.createOscillator()
      const volume = audio.createGain()
      voice.type = 'sawtooth'
      voice.frequency.value = 140
      volume.gain.value = 0
      voice.connect(volume).connect(out)
      voice.start()
      setInterval(() => (volume.gain.value = talking ? 0.12 + Math.random() * 0.12 : 0), 60)
      tracks.push(out.stream.getAudioTracks()[0])
    }
    return new MediaStream(tracks)
  }
}
