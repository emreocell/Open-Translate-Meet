<p align="center">
  <a href="#quick-start"><img src="docs/images/banner.webp" alt="Open Translate Meet. Speak your language. Hear theirs in yours." width="100%"></a>
</p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">Türkçe</a>
</p>

<p align="center">
  <a href="https://github.com/emreocell/Open-Translate-Meet/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/emreocell/Open-Translate-Meet/ci.yml?branch=main&label=tests&style=flat-square&labelColor=0b0e14&color=2b5fe0" alt="Tests"></a>
  <a href="https://github.com/emreocell/Open-Translate-Meet/releases/latest"><img src="https://img.shields.io/github/v/release/emreocell/Open-Translate-Meet?label=release&style=flat-square&labelColor=0b0e14&color=2b5fe0" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-2b5fe0?style=flat-square&labelColor=0b0e14" alt="License: Apache 2.0"></a>
  <a href="https://github.com/emreocell/Open-Translate-Meet/pkgs/container/open-translate-meet"><img src="https://img.shields.io/badge/Docker-ghcr.io-2b5fe0?style=flat-square&labelColor=0b0e14&logo=docker&logoColor=white" alt="Docker"></a>
  <a href="docs/BOTS.md"><img src="https://img.shields.io/badge/MCP-built_in-2b5fe0?style=flat-square&labelColor=0b0e14&logo=modelcontextprotocol&logoColor=white" alt="MCP built in"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#features">Features</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#bring-your-ai">Bring your AI</a> ·
  <a href="#use-another-model">Models</a> ·
  <a href="#documentation">Documentation</a>
</p>

**Open Translate Meet** is a video meeting app with a live interpreter. Everyone picks a language, talks as usual, and hears and reads the others in their own.

You run it yourself. It is one file without a database or a separate media server, and the only thing it needs is an API key for Gemini, which you can get for free.

## Quick start

Get a free key from [Google AI Studio](https://aistudio.google.com/apikey). Then pick one:

**Download** the archive for your system from the [latest release](https://github.com/emreocell/Open-Translate-Meet/releases/latest), unpack it, and run

```sh
./otm setup    # asks for the key
./otm          # open http://localhost:8080
```

On Windows, type `.\otm` instead of `./otm`.

**Or use Docker**

```sh
docker run -p 8080:8080 -p 3478:3478/udp -p 3478:3478/tcp \
  -e OTM_PUBLIC_IP=127.0.0.1 -e GEMINI_API_KEY=your-key \
  ghcr.io/emreocell/open-translate-meet
```

Firefox sends no media to `127.0.0.1`. To use it, or to let other devices join, put your computer's own address there, such as `192.168.1.20`.

Meetings work without a key too, only without the interpreter. With several free keys, separated by commas, `otm` spreads the work and moves on when one is used up. See [Providers](docs/PROVIDERS.md#several-keys).

<details>
<summary><b>macOS or Windows warns about the file</b></summary>
<br>

The programs are not signed. On macOS, allow it once with `xattr -d com.apple.quarantine otm`. On Windows, choose *More info* and *Run anyway*. Every release lists checksums, and `gh attestation verify <archive> --repo emreocell/Open-Translate-Meet` proves that GitHub built it from this code.

</details>

### Share it from your own computer

```sh
./otm --tunnel
```

This prints a public `https://….trycloudflare.com` address, through a free Cloudflare Tunnel. No server, domain or account. It needs [cloudflared](docs/DEPLOYMENT.md#from-your-own-computer), and sound and pictures travel directly through your home router.

Only for your own devices, or your team? `./otm --tailscale` gives the server an `https://` address in your [Tailscale](docs/DEPLOYMENT.md#on-your-tailscale-network) network that nobody else can open.

<details>
<summary><b>On a server, with your own domain</b></summary>
<br>

Point the domain at the server, open ports 80, 443 and 3478 (UDP and TCP), and start it with the domain. The certificate comes by itself.

```sh
OTM_DOMAIN=meet.example.com GEMINI_API_KEY=your-key OTM_CREATE_KEY=a-passphrase ./otm
```

Docker Compose, systemd and reverse proxies are covered in [Deployment](docs/DEPLOYMENT.md).

</details>

<details>
<summary><b>Inside your own site</b></summary>
<br>

```html
<script src="https://meet.example.com/embed.js" async></script>
<translate-meeting room="abc-defg-hij" name="Ada" lang="en"></translate-meeting>
```

Allow your site on the server first, with `OTM_EMBED_ORIGINS`. See [Embedding](docs/EMBEDDING.md).

</details>

## Features

<table>
  <tr>
    <td width="50%"><img src="docs/images/language.webp" alt="The language menu in a meeting"><br><b>Choose what you hear.</b> The original voice stays in the background, as loud as you like.</td>
    <td width="50%"><img src="docs/images/transcript.webp" alt="The transcript next to the meeting"><br><b>Read along.</b> Captions and the transcript show the translation and the original words.</td>
  </tr>
  <tr>
    <td><img src="docs/images/chat.webp" alt="The translated chat"><br><b>Chat in any language.</b> Each reader sees it in their own.</td>
    <td><img src="docs/images/notes.webp" alt="Meeting notes with decisions and tasks"><br><b>Leave with notes.</b> A summary with decisions and tasks, in your language.</td>
  </tr>
</table>

| | |
| --- | --- |
| **In the meeting** | Screen sharing, chat, raised hands and animated reactions. Grid or speaker view, full screen, and any picture large with one tap. |
| **Your picture** | Blur your background, or put a scene or your own picture behind you. It is made on your device, and the server never sees your room. |
| **Files** | Pictures and documents in the chat. Their content is checked, and they are never written to a disk. |
| **Your words** | A list of names and terms, so that the interpreter gets your product names right. |
| **While you work** | A mini window shows who speaks, or the shared screen. Push to talk and other shortcuts: press `?` to see them. |
| **On a phone** | Front and back camera, a QR code that brings it into the meeting on your screen, and a data saver for weak connections. |
| **Sound** | Noise suppression, a hint when you talk while muted, and a volume for each person. |
| **Privacy** | Waiting room, passwords and a lock. The server never writes chat, files or transcripts to its disk. |
| **To keep** | Hosts record the meeting to their own computer, and everybody sees that while it runs. Everybody can save the transcript, notes and chat, or get them by mail. |

<img src="docs/images/backgrounds.webp" alt="Four people in a meeting: Maya in front of city lights, Kenji in front of northern lights, Lucía in a studio and Deniz with a blurred kitchen. The chat holds a picture and a PDF" width="100%">

**Show yourself, not your room.** Blur what is behind you, or choose a still, an animated scene or your own picture. Drop pictures and documents into the chat.

<img src="docs/images/host.webp" alt="A host puts Lucía in front for everyone and opens the menu with mute, camera off and remove" width="100%">

**Hosts keep order.** They mute somebody, turn off a camera or a shared screen, put one picture in front for everyone, decide what guests may use, remove and block people, and name co-hosts. Nobody can turn on somebody else's microphone or camera, only ask for it.

<img src="docs/images/themes.webp" alt="The start page in six themes: blue, purple, green, orange, pink and gray" width="100%">

**Six themes, light and dark.** Everyone picks their own, and `OTM_THEME` sets the one your visitors see first.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.webp">
  <img src="docs/images/flow-light.webp" alt="Kenji speaks Japanese. The otm server forwards his voice and video, and asks one interpreter per language. Maya hears English, Lucía hears Spanish and Deniz hears Turkish. Bots join over MCP or WebSocket. Gemini, OpenAI or your own model translates." width="100%">
</picture>

Interpreting happens on the server, so ten people who listen in Spanish cost as much as one, silence costs nothing, and your API key never reaches a browser.

| | |
| --- | --- |
| Download | about 21 MB, web app included |
| Memory when idle | 11 MB |
| Memory in a call with four cameras and four languages | 41 MB |
| Needs a database, Redis, or a media server | no |

<sub>Measured with version 1.0.0 in its container on Linux x64, with a stand-in for the interpreter.</sub>

## Bring your AI

<img src="docs/images/invite-ai.webp" alt="The dialog that invites an AI into the meeting" width="100%">

Agents are participants with a name, a voice and a raised hand. The host opens **Invite an AI**, and gets a key for this one meeting:

```sh
claude mcp add --transport http meeting https://meet.example.com/mcp --header "Authorization: Bearer otm_..."
```

> *Join abc-defg-hij as Scribe. Listen, answer questions about our API, and write the action items into the chat at the end.*

Say *"look at my camera"* or *"look at my screen"*, and the agent asks for one picture. You allow it once or for this meeting, everybody sees that it looked, and it never gets the video. See [Looking](docs/BOTS.md#looking-at-a-camera-or-a-screen).

Any MCP client works. Voice bots can use a plain [WebSocket with raw audio](docs/BOTS.md#websocket-for-voice-bots) instead, without WebRTC.

## Use another model

| | Interpreting | Chat and notes |
| --- | --- | --- |
| **Gemini** | `gemini-4-live-translate` | `gemini-3.5-flash-lite` |
| **OpenAI** | `gpt-realtime-translate` | `gpt-6-luna` |
| **Ollama, Groq, OpenRouter, vLLM…** | | any model with an OpenAI-compatible API |
| **Anything else** | a [small adapter](examples/speech_adapter.py) in any language | |

Model names are settings, so a new model needs no new version. Name several and they step in for each other. See [Providers](docs/PROVIDERS.md) for costs, several keys, and the adapter protocol.

## Good to know

- Media is encrypted on the way, but not end to end. The server has to hear speech to have it interpreted. See [Security](SECURITY.md).
- The server records nothing. Chat, files and transcripts live in memory and disappear with the meeting. A host can record in their own browser, and everybody sees that while it runs. With a mail account, people can have the words sent to themselves.
- One server holds many meetings, but a meeting lives on one server. Rooms take up to 50 people by default.
- Blocking somebody works per browser, and a private window gets around it. Turn on the waiting room when it matters.
- Made for current versions of Chrome, Edge, Firefox and Safari. Every change is tested with real calls in Chromium and Firefox.

## Documentation

[Configuration](docs/CONFIGURATION.md) · [Deployment](docs/DEPLOYMENT.md) · [Providers](docs/PROVIDERS.md) · [Bots and AI agents](docs/BOTS.md) · [Embedding](docs/EMBEDDING.md) · [Changelog](CHANGELOG.md)

## Contributing

`cargo run` starts a server, and no key is needed for it. [CONTRIBUTING.md](CONTRIBUTING.md) shows the way around. A translation of the interface is a good first step: it is [one file](web/src/locales/en.ts).

## License

[Apache 2.0](LICENSE), for private and commercial use. Built with [str0m](https://github.com/algesten/str0m), [axum](https://github.com/tokio-rs/axum), [rmcp](https://github.com/modelcontextprotocol/rust-sdk), [Svelte](https://svelte.dev) and [lottie-web](https://github.com/airbnb/lottie-web).

The animated emoji are Google's [Noto Animated Emoji](https://googlefonts.github.io/noto-emoji-animation/), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The people in the pictures do not exist, an image model made them.

<p align="center">
  <br>
  <sub>Made by <a href="https://github.com/emreocell">Emre Öcel</a> · <a href="https://emreocel.com">emreocel.com</a></sub>
</p>
