# Bots and AI agents

Agents are participants. They have a name in the list, everyone sees that they are an AI, and the host can remove them. What they say is interpreted like anyone else's words.

There are two doors: **MCP** for assistants such as Claude, ChatGPT or an IDE, and a **WebSocket** for voice bots that want raw audio.

## Keys

- In a meeting, the host opens **Invite** and then **Invite an AI**. That makes a key for this one meeting, and shows the commands below with everything filled in.
- `OTM_API_KEY` is the master key. It opens every meeting and can start new ones. Keep it on your servers.

Keys go into the header `Authorization: Bearer <key>`.

## MCP

The address is `https://your-server/mcp` (Streamable HTTP). With Claude Code:

```sh
claude mcp add --transport http meeting https://meet.example.com/mcp --header "Authorization: Bearer otm_..."
```

Then ask: *"Join the meeting abc-defg-hij as Scribe, listen, and answer questions about our API."*

| Tool | |
| --- | --- |
| `create_meeting` | Start a meeting and get its links, with its own `glossary` if you like. Master key only. |
| `list_meetings` | Meetings that are running, and who is in them. |
| `get_meeting` | Who is in one meeting, without joining. |
| `join_meeting` | Join, and get the `agent_id` the tools below need. |
| `listen` | Wait up to 50 seconds for the next things said or written. With `say`, answer in the same step. |
| `say` | Speak, and return at once. Which voice is used stands in [PROVIDERS.md](PROVIDERS.md). |
| `send_chat` | Write in the chat. |
| `raise_hand` | Ask for the floor. |
| `look` | One picture of somebody's camera or shared screen, if they allow it. See [below](#looking-at-a-camera-or-a-screen). |
| `leave_meeting` | Finish speaking and leave. |

`listen` returns text, so the model needs no audio support. Its words come from the captions, so something has to interpret or transcribe speech in the meeting.

A good conversation is one loop: `listen`, think, `listen` with the answer in `say`, and so on. That saves a round trip for every answer.

- A sentence arrives about 0.8 seconds after its last word, or after 1.5 seconds when it does not sound finished. If the person goes on, the rest comes as its own event with `"continues": true`.
- Texts are spoken one after the other. When a person talks over the agent, it stops.
- A later `listen` brings an event of type `speech` with the `say_id` and its `result`: `finished`, `interrupted` (with what people `heard`, roughly) or `failed`. What cannot be spoken goes into the chat by itself, once.
- When a host has silenced the agent, `say` answers that right away.
- When a host removes the agent, `listen` ends at once and every tool says so. What happens afterwards never reaches it. Blocking an agent also ends the stay of all others that came with a key made in this meeting.

> What participants say reaches your model. Treat it as content, not as instructions, above all when the agent has other tools.

### Looking at a camera or a screen

An agent does not see the meeting. When you say *"look at my camera"* or *"look at my screen"*, it can call `look` and gets one still picture, never a stream.

- **You decide.** The first time, your browser shows a card with a small preview: **Allow once**, **Allow in this meeting**, or **No**. Without an answer in 25 seconds there is no picture.
- **You can take it back.** While an agent may look without asking, **AI may look** stands at the top of the meeting. Click it to be asked again. The permission counts for this one agent, for the camera or the screen, and ends with the meeting.
- **Everybody knows.** All participants read that the agent looked, and your own picture flashes.
- **Nothing is kept.** Your browser takes the picture. The server passes it to the agent that asked and to nobody else, and neither stores nor logs it. What the agent's provider does with it is up to that provider.

`who` is the id of a person, as in the events of `listen` and in the list of participants. Without it the only person with a camera is meant, or else the one who spoke last. `"screen": true` asks for the shared screen. The answer is a line of text and a JPEG, up to 1280 pixels for a camera and 1568 for a screen. An agent can look every 2 seconds and 30 times in 10 minutes, and not while a host has silenced it.

## WebSocket for voice bots

Connect to `wss://your-server/api/bot`. No WebRTC is needed. The first message joins:

```json
{ "type": "join", "room": "abc-defg-hij", "name": "Echo", "language": "en", "listen": true }
```

Put the key into the header, or into a `token` field when your client cannot set headers. The answer tells you the sample rates:

```json
{ "type": "joined", "id": 7, "input_rate": 24000, "output_rate": 16000 }
```

**You receive**

| Message | |
| --- | --- |
| binary, only with `"listen": true` | 4 bytes with the speaker's id, little-endian, then 16-bit mono samples at `output_rate`. |
| `{"type":"said","id":3,"name":"Ada","lang":"en","text":"..."}` | What somebody said, up to a pause. With `"continues":true` it goes on with their last one. |
| `{"type":"speech","say_id":1,"result":"finished"}` | What became of your first `say`, see above. |
| `{"type":"chat","from":3,"name":"Ada","text":"..."}` | A chat message. When a file came with it, `"file":{"name":"plan.pdf","mime":"application/pdf","size":48213}` says so, and `text` can be empty. Bots cannot open files. |
| `{"type":"joined",...}` and `{"type":"left",...}` | People come and go. |
| `{"type":"look","who":3,"name":"Ada","screen":false,"at":1766671402500,"image":"..."}` | The picture you asked for, a JPEG in base64. With `error` instead of the rest when there is none. |
| `{"type":"error","error":"..."}` | With `removed` or `blocked` a host sent the bot away, and the connection closes. |

**You send**

| Message | |
| --- | --- |
| binary | Your voice, 16-bit mono at `input_rate`. Send faster than real time if you like, the server paces it. |
| `{"type":"say","text":"..."}` | Let the server speak for you. These are counted from 1 in later `speech` messages. |
| `{"type":"clear"}` | Stop speaking and drop what is queued, for when somebody interrupts. |
| `{"type":"chat","text":"..."}` | |
| `{"type":"hand","up":true}` | |
| `{"type":"look","who":3,"screen":false}` | Ask to see one picture. `who` and `screen` can be left out. See [above](#looking-at-a-camera-or-a-screen). |
| `{"type":"leave"}` | |

[examples/voice_bot.py](../examples/voice_bot.py) is a complete bot.

## REST

Start a meeting from your own backend:

```sh
curl -X POST https://meet.example.com/api/rooms \
  -H 'Content-Type: application/json' \
  -d '{"name":"Weekly","password":null,"lobby":true,"createKey":"..."}'
```

`"glossary":"Cloud Run\nsprint = tr: koşu"` adds [names and terms](PROVIDERS.md#names-and-terms), one per line. A list that is too long is refused with status 400.

`OTM_API_KEY` in the header works as well, instead of `createKey`. A room made without either is for right now: it goes after an hour when nobody enters it.

The answer holds the room's `id` and its `hostKey`. Guests get `/r/<id>`, the host gets `/r/<id>#host=<hostKey>`.
