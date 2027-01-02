# Translation providers

Two jobs can go to different providers. **Speech** listens to a person and speaks the translation. **Text** translates chat and writes meeting notes.

| | Speech | Text | Agents can speak | Set |
| --- | --- | --- | --- | --- |
| Gemini | `gemini-4-live-translate` | `gemini-3.5-flash-lite` | yes, `gemini-4-live` | `GEMINI_API_KEY` |
| OpenAI | `gpt-realtime-translate` | `gpt-6-luna` | yes, `gpt-realtime-2.1-mini` | `OPENAI_API_KEY` |
| Any OpenAI-compatible text model | | yes | | `OTM_TEXT_URL`, `OTM_TEXT_MODEL` |
| Your own speech model | through the bridge | | with their own audio | `OTM_SPEECH=bridge`, `OTM_SPEECH_URL` |

Captions for people who only want the original words use a cheaper transcription model of the same provider.

Models change often. When a new one comes out, set `OTM_SPEECH_MODEL` or `OTM_TEXT_MODEL`. No update is needed.

## Names and terms

Interpreters stumble over product names and acronyms. Hosts can list them under **Host controls**, or in the options of a new meeting, one per line:

```
Cloud Run
sprint = koşu
kick-off = es: reunión inicial
```

`Cloud Run` stays as it is. `sprint` becomes `koşu` in every language, and the last line counts only for Spanish. Two columns pasted from a spreadsheet work too. A list has at most 100 lines, 200 characters in each and 4,000 in all. It stays with the meeting, and guests do not see it. [`OTM_GLOSSARY` and `OTM_GLOSSARY_FILE`](CONFIGURATION.md#translation) fill a list for all meetings. Where both name a term, the meeting's own line wins.

The names of the people in the meeting go along by themselves.

| | Uses the list |
| --- | --- |
| Speech with Gemini | yes, as instructions to the interpreter |
| Speech with OpenAI | no, `gpt-realtime-translate` documents no way to pass it |
| Speech through the bridge | yes, your adapter gets it |
| Chat and meeting notes | yes, with every provider |
| Captions in the original words | no, except through the bridge |

A change reaches the interpreter after the sentence that is being spoken. The list is a hint: models follow it most of the time, not always. Nobody corrects captions afterwards.

## The voice of AI agents

Bots can send their own audio. For agents that only write, `otm` reads the text aloud and tries these in order, each with every key before the next one:

1. `gemini-4-live`, told to read and not to answer. `otm` compares its transcript with the text and stops it when it says something else. `OTM_VOICE_MODEL` names another Gemini Live model.
2. `gemini-3.8-flash-tts`, then `gemini-3.8-flash-lite-tts`. Free keys allow each of them only a few times a day.
3. `gpt-realtime-2.1-mini`, with an OpenAI key.
4. The chat. When nobody has made a sound after ten seconds, or everything is used up, people read the text there, and the agent is told.

Interpreters go first: a Gemini key that already runs four of them does not read aloud with `gemini-4-live`.

## What it costs

One session interprets one speaker into one language, and everyone who listens in that language shares it. Silence is not sent. So the cost follows the time people really speak, times the number of *other* languages in the room:

> A one-hour call in English and Turkish, one person speaking at a time, is about 60 minutes of interpreting, however many people are in it.

At the list prices of December 2026 that is close to $2 with either Gemini or OpenAI. Gemini also has a free tier. Check their current prices, and use `OTM_MAX_SESSIONS` as a ceiling.

## Several keys

Free keys allow little: few requests a minute, and few interpreters at the same time. Give `otm` more than one and it spreads the work:

```sh
GEMINI_API_KEY=first-key,second-key,third-key
OPENAI_API_KEY=backup-key
```

- A new interpreter goes to the key with the least to do.
- A key that is used up, refused or slow to answer rests for a while: a minute at first, longer each time, half an hour at most. When Google says that a limit counts by the day, that model rests with that key until midnight Pacific time, and when it counts by the minute, for one minute. The next key takes over in the middle of the meeting, with the words that were waiting.
- When a key breaks under too much work, `otm` remembers how much it took and stays below that. Every ten minutes it tries one more.
- When all keys of the first provider rest or are full, the second one helps out. By default Gemini comes first and OpenAI second. `OTM_SPEECH=openai,gemini` and `OTM_TEXT=openai,gemini` change the order, and `OTM_SPEECH=gemini` uses Gemini alone.

The same goes for chat, notes and the voice of agents. The start of `otm` shows what it found, and `OTM_LOG=otm=debug` shows each change of keys. Only the number of a key is ever logged.

Google counts limits per project, not per key, so several keys from one project do not add up. Its terms also forbid getting around the limits, so check them before you combine free accounts.

### Free and paid Gemini keys

Put keys of projects with billing into `GEMINI_PAID_API_KEY`. They step in when the free ones rest or are full, so they cost money only then.

Google's [terms](https://aistudio.google.com/docs/terms) allow only paid keys for people in the European Economic Area, Switzerland and the United Kingdom, and Google may use what goes through free keys to improve its products. When you open a server to the public, set:

```sh
OTM_PAID_ONLY_IN=EEA
```

As soon as somebody from there is in a meeting, that whole meeting uses paid keys only, for speech, chat, notes and the voice of agents. Without a paid key they still meet and chat, but nothing is translated. You can list countries yourself, such as `DE,FR,US`. A key in `OTM_SPEECH_KEY` or `OTM_TEXT_KEY` counts as free when it is for Gemini.

`otm` learns the country from Cloudflare, so this needs `--tunnel`, `OTM_TUNNEL_TOKEN`, or `OTM_TRUST_PROXY` behind Cloudflare. A visitor whose country is unknown counts as one from the list.

## Several meetings at once

`OTM_MAX_SESSIONS` says how many interpreters may work at the same time. A meeting that is alone may use them all. When another one needs an interpreter and none is left, the meeting with the most gives one back, first of all one whose speaker is silent.

`OTM_SPEECH_MODEL`, `OTM_SPEECH_URL` and `OTM_SPEECH_KEY` belong to the first provider in the list, and so do their `OTM_TEXT_` counterparts.

## Mixing providers

Interpret with Gemini, but keep chat and notes on your own machine with [Ollama](https://ollama.com):

```sh
GEMINI_API_KEY=...
OTM_TEXT_URL=http://localhost:11434/v1
OTM_TEXT_MODEL=gemma4
```

With an address of your own, chat and notes go nowhere else, whatever keys are set. To allow a backup, name it: `OTM_TEXT=openai,gemini`.

## Connecting your own speech model

The bridge is a small WebSocket protocol. You write an adapter, `otm` connects to it:

```sh
otm --speech bridge --speech-url ws://localhost:9000
```

`otm` opens one connection per speaker and target language. Text frames carry JSON. Binary frames carry 16-bit little-endian mono samples.

**From `otm` to the adapter**

| Message | |
| --- | --- |
| `{"type":"start","target":"tr","input_rate":16000,"output_rate":24000}` | Always first. `target` is `null` when only the original words are wanted. |
| the same message, more fields | `"glossary":[{"term":"Cloud Run"},{"term":"sprint","translation":"koşu"}]` holds the [names and terms](#names-and-terms) for this language, and `"names":["Ada"]` the people in the meeting. Both are missing when empty. People in the meeting write them, so treat them as data. |
| binary | Speech at 16 kHz. Only sent while the person speaks. |
| `{"type":"pause"}` | The person stopped. A good moment to finish the phrase. |

**From the adapter to `otm`**

| Message | |
| --- | --- |
| `{"type":"ready"}` | Send it once the model is loaded. No audio comes before. |
| `{"type":"source","text":"Hello","lang":"en"}` | What was said. Send it in pieces if you can. They are joined together. |
| `{"type":"translation","text":"Merhaba"}` | The translation, in pieces too. |
| binary | The translated voice at 24 kHz. Leave it out for captions only. |
| `{"type":"error","text":"..."}` | Ends the session. `otm` tries again later. |

`OTM_SPEECH_KEY` is sent as `Authorization: Bearer`. [examples/speech_adapter.py](../examples/speech_adapter.py) is a complete adapter to start from.
