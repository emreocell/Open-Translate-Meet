// Stands in for the paid models while the tests run. It speaks the protocol of docs/PROVIDERS.md:
// it repeats the voice it hears and says the same line in every language. The second server answers
// like an OpenAI-compatible text model. The third takes mails, which never go any further.
//
// To try the interpreter without a key, start this and then:
//   otm --speech bridge --speech-url ws://127.0.0.1:8191

import { createServer } from 'node:http'
import { createServer as listen } from 'node:net'
import { WebSocketServer } from 'ws'

const LINES = {
  en: 'Good morning, shall we start?',
  tr: 'Günaydın, başlayalım mı?',
}
const line = (lang) => LINES[lang.split('-')[0]] ?? `[${lang}] ${LINES.en}`

/** 16 kHz to 24 kHz: every second sample twice */
function faster(input) {
  const samples = new Int16Array(
    input.buffer.slice(input.byteOffset, input.byteOffset + input.length),
  )
  const output = new Int16Array(Math.floor((samples.length * 3) / 2))
  for (let i = 0; i < output.length; i++) output[i] = samples[Math.floor((i * 2) / 3)]
  return Buffer.from(output.buffer)
}

/** The first port is for speech, the next one for text, and the one after the next for mail. */
const port = Number(process.argv[2] ?? 8191)
const speech = new WebSocketServer({ host: '127.0.0.1', port })
speech.on('connection', (socket) => {
  const send = (message) => socket.send(JSON.stringify(message))
  let target = null
  // Samples since the last line. The microphone of the tests beeps without ever pausing.
  let heard = Infinity
  socket.on('message', (data, binary) => {
    if (binary) {
      heard += data.length / 2
      if (heard > 16_000 * 4) {
        heard = 0
        send({ type: 'source', text: LINES.en, lang: 'en' })
        if (target) send({ type: 'translation', text: line(target) })
      }
      if (target) socket.send(faster(data))
      return
    }
    const message = JSON.parse(data)
    if (message.type === 'pause') heard = Infinity
    if (message.type !== 'start') return
    target = message.target
    send({ type: 'ready' })
  })
})

/** What came by mail, for the tests to read */
const mails = []
listen((socket) => {
  socket.setEncoding('latin1')
  socket.on('error', () => {})
  let mail = { to: [], data: '' }
  let text = ''
  let reading = false
  socket.write('220 test\r\n')
  socket.on('data', (piece) => {
    text += piece
    for (;;) {
      const end = text.indexOf(reading ? '\r\n.\r\n' : '\r\n')
      if (end < 0) return
      const part = text.slice(0, end)
      text = text.slice(end + (reading ? 5 : 2))
      if (reading) {
        mails.push({ ...mail, data: part })
        mail = { to: [], data: '' }
        reading = false
      } else if (/^data/i.test(part)) {
        reading = true
        socket.write('354 go on\r\n')
        continue
      } else if (/^quit/i.test(part)) return socket.end('221 bye\r\n')
      const to = /^rcpt to:<(.*?)>/i.exec(part)
      if (to) mail.to.push(to[1])
      socket.write('250 ok\r\n')
    }
  })
}).listen(port + 3, '127.0.0.1')

createServer(async (request, response) => {
  let body = ''
  for await (const part of request) body += part
  response.setHeader('content-type', 'application/json')
  if (!body) return response.end(JSON.stringify(mails))
  const [system, user] = JSON.parse(body).messages.map((m) => m.content)
  const [, lang] = /code ([\w-]+)/.exec(system)
  const content = `[${lang}] ${user}`
  response.end(JSON.stringify({ choices: [{ message: { content } }] }))
}).listen(port + 1, '127.0.0.1')
