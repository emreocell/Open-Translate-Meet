# Changelog

## Unreleased

- A new start page: an example meeting with four people, in the language of whoever looks at it.
- The app speaks 13 languages. New are Arabic, Bengali, Chinese, French, German, Hindi, Indonesian, Japanese, Portuguese, Russian and Spanish.
- Lists of languages show flags.
- Meetings share the interpreters. When none is left, the meeting that holds the most gives one to a meeting that needs it.
- A key that breaks under too much work gets less of it afterwards.
- `GEMINI_PAID_API_KEY` holds paid keys, which step in after the free ones, and `OTM_PAID_ONLY_IN=EEA` keeps free keys away from countries where Google does not allow them.
- Gemini keys can be added and removed while meetings run, over `/api/admin` with `OTM_ADMIN_KEY`.
- `OTM_BOOKING_URL` puts a button on the start page that leads to your booking page.
- A long name of a microphone or speaker no longer makes the sound settings wider than a phone.

## 1.0.0

A new program under the old name. Nothing of the PHP version is left in it.

- One Rust binary with the web app inside. LiveKit, PHP, Composer and FFmpeg are no longer needed.
- Its own media server, with simulcast, screen sharing, and TCP for networks that block UDP.
- Speech is interpreted on the server, once per language instead of once per listener.
- Gemini, OpenAI, any OpenAI-compatible text model, and a bridge for your own speech model.
- Several API keys share the work. When one is used up or slow, the next one or another provider takes over.
- An MCP server and a WebSocket for AI agents and voice bots. Agents hear a sentence about a second after it ends, keep listening while they speak, stop when somebody talks over them, and write in the chat when no voice is available.
- An AI can look at a camera or a shared screen: one picture, when somebody asks for it and the person allows it.
- `otm --tunnel` shares a meeting from your own computer, through a free Cloudflare Tunnel, and `otm --tailscale` with your own devices.
- A mini window shows who speaks, or the shared screen, while you work in another tab.
- Hosts can record a meeting as a video file, with the shared screen, captions and the interpreter's voice. It is made in their browser and stays on their computer.
- Hosts can mute, stop cameras and shared screens, remove and block people, choose co-hosts, and decide what guests may use.
- Any picture gets large with one tap, on your own screen only. A host can put one in front for everybody. Automatic, grid and speaker view, full screen, and a corner picture that goes where you drag it.
- Phones change between the front and the back camera, also in the middle of a meeting.
- A weak connection is noticed and explained, with a switch that saves data. Whoever talks while muted gets a hint.
- Push to talk and other keyboard shortcuts. Press `?` to see them.
- A QR code brings a phone into the very meeting that is on the screen.
- A new interface, in English and Turkish, with six themes, light and dark.
- HTTPS with a certificate from Let's Encrypt, by naming a domain.

Not carried over: booking with calendars and email, attachments in the chat, the administration panel, transcripts kept on the server, and ten of the twelve interface languages. The old code stays on the branch `legacy-php`.
